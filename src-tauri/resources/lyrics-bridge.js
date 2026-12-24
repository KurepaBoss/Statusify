(async function lyricsBridge() {
    while (!Spicetify?.Player?.data || !Spicetify?.CosmosAsync) {
        await new Promise(r => setTimeout(r, 300));
    }
    await new Promise(r => setTimeout(r, 1000));
    console.log("[LyricsBridge] Loaded.");

    // Version of THIS bridge. Statusify compares the shipped file with the
    // copy injected into Spotify byte-for-byte, so any edit (this bump
    // included) makes it offer `spicetify apply`. 2.1: word/syllable timing,
    // queue + next-track lyric prefetch, player state, volume/skip-to, beats.
    // 2.2: track changes, pause and resume are reported the moment Spotify
    // announces them (not on the next 500 ms poll), a lyric request that hangs
    // is abandoned after 5-6 s (and at once when the track has moved on), and
    // the reconnect after a dropped socket backs off from 250 ms instead of
    // waiting a flat 3 s. 2.4: lyrics come from Spotify only; Statusify itself
    // asks LRCLIB when there are none.
    const BRIDGE_VERSION = "2.4.0";

    let ws             = null;
    let reconnectTimer = null;
    let reconnectAttempt = 0;
    let lastTrackUri   = "";   // tracks what we last sent a track_change for

    // ── In-memory storage for synced lyrics ──────────────────────
    let currentLyrics = null;  // { mode: "synced", synced: [{startMs, words}, ...], plain: [...] }

    // ── Song position ────────────────────────────────────────────
    // Spicetify's getProgress() is the clock counted on from the player's last
    // report. When the sound starts late or stalls (loading, a busy PC) no new
    // report comes, and it stays that far ahead of what is heard for the rest
    // of the song. Spotify's player also says where it really is, but only
    // when asked, and not on every build: it is asked on every tick, and the
    // difference is kept until the next report.
    const FIX_MIN_MS = 120;     // less than this is only the time asking takes
    const STEADY_MS = 250;      // an answer that moves unlike the clock is not used
    const ASK_TIMEOUT_MS = 3000;
    let positionFix = { key: "", ms: 0 };
    let lastAnswer = null;      // { key, at, pos }
    let askedAt = 0;            // 0: no question open

    /** Changes with every report of the player: track, seek, pause, resume. */
    function reportKey() {
        const st = Spicetify.Player.origin?._state;
        return `${Spicetify.Player.data?.item?.uri}|${st?.timestamp}|${st?.positionAsOfTimestamp}`;
    }

    function songPosition() {
        const p = Spicetify.Player.getProgress();
        return positionFix.ms && positionFix.key === reportKey() ? Math.max(0, Math.round(p + positionFix.ms)) : p;
    }

    async function checkPosition() {
        const player = Spicetify.Platform?.PlayerAPI?._contextPlayer;
        // Playing on another device: this PC's player has nothing to say.
        if (typeof player?.getPositionState !== "function" || Spicetify.Platform?.PlaybackAPI?._isLocal === false) return;
        const start = Date.now();
        if (askedAt && start - askedAt < ASK_TIMEOUT_MS) return;
        askedAt = start;
        const key = reportKey();
        try {
            const pos = Number((await player.getPositionState({}))?.position);
            if (askedAt !== start) return; // given up on; a newer question is open
            const now = Date.now();
            if (!Number.isFinite(pos) || key !== reportKey() || !Spicetify.Player.isPlaying()) return;
            const at = (start + now) / 2;
            const before = lastAnswer;
            lastAnswer = { key, at, pos };
            // Some builds repeat an old answer. Only one that has moved on
            // with the clock since the answer before it is believed.
            if (before?.key !== key || Math.abs((pos - before.pos) - (at - before.at)) > STEADY_MS) return;
            const off = pos - (Spicetify.Player.getProgress() - (now - at));
            positionFix = { key, ms: Math.abs(off) >= FIX_MIN_MS ? off : 0 };
        } catch (e) { /* not on this build: getProgress() alone, as before */ }
        finally { if (askedAt === start) askedAt = 0; }
    }

    // After a freeze (a very busy PC, sleep) the sound goes on where it
    // stopped, but Spotify's clock has run on, and on Linux nothing passive
    // tells: getPositionState and MPRIS are both ahead until the next seek or
    // pause. A seek by nothing makes the player report again; it costs a gap of
    // about 10 ms, so it is done once per freeze and never as a routine.
    // A worker keeps the time: a page's own timers are also held back when the
    // window is hidden or busy, which is not a freeze.
    const FREEZE_MS = 700;
    const RESYNC_AFTER_MS = 1000;   // let the sound come back first
    const RESYNC_EVERY_MS = 10000;
    let resyncTimer = null;
    let resyncedAt = 0;

    function onFreeze() {
        if (resyncTimer) return;
        const wait = Math.max(RESYNC_AFTER_MS, resyncedAt + RESYNC_EVERY_MS - Date.now());
        resyncTimer = setTimeout(async () => {
            resyncTimer = null;
            const api = Spicetify.Platform?.PlayerAPI;
            if (typeof api?.seekBy !== "function" || !Spicetify.Player.isPlaying()
                || Spicetify.Platform?.PlaybackAPI?._isLocal === false) return;
            resyncedAt = Date.now();
            try {
                await api.seekBy(0);
                console.log("[LyricsBridge] Resynced after a freeze.");
            } catch (e) { /* an ad, or nothing to seek in */ }
        }, wait);
    }

    function watchForFreezes() {
        try {
            const src = `let last = Date.now(); setInterval(() => { const now = Date.now(); if (now - last > ${FREEZE_MS}) postMessage(now - last); last = now; }, 250);`;
            const w = new Worker(URL.createObjectURL(new Blob([src], { type: "text/javascript" })));
            w.onmessage = onFreeze;
        } catch (e) { /* no worker: a seek or a pause still puts it right */ }
    }

    function connect() {
        if (ws?.readyState === WebSocket.OPEN) return;
        ws = new WebSocket("ws://127.0.0.1:8765");

        ws.onopen = async () => {
            console.log("[LyricsBridge] Connected.");
            clearTimeout(reconnectTimer);
            reconnectAttempt = 0;
            lastTrackUri = "";
            send({ type: "hello", version: BRIDGE_VERSION });
            sendPlayerState(true);
            // Retry loop in case Player.data isn't populated immediately.
            for (let attempt = 0; attempt < 8; attempt++) {
                if (ws?.readyState !== WebSocket.OPEN) break;
                const item = Spicetify.Player.data?.item;
                const uri  = item?.uri;
                console.log(`[LyricsBridge] startup attempt ${attempt} — uri:`, uri);
                if (uri) {
                    lastTrackUri = uri;
                    const posMs   = songPosition();
                    const durMs   = parseInt(item.metadata?.["duration"] || item.duration_ms || 0);
                    const playing = Spicetify.Player.isPlaying();
                    // Always send track info — don't gate on isPlaying() which can
                    // transiently return false even when music is playing.
                    await sendTrackAndLyrics(item);
                    send({ type: "position", position_ms: posMs, duration_ms: durMs, is_playing: playing });
                    if (!playing) send({ type: "paused" });
                    break;
                }
                await new Promise(r => setTimeout(r, 300));
            }
        };

        ws.onmessage = async (ev) => {
            try {
                const msg = JSON.parse(ev.data);
                if (msg.type === "request_state") {
                    // Do NOT clear fetchingUris here. onopen has usually just
                    // started a fetch for this very track; clearing the guard
                    // let a second one run alongside it, sending track_change
                    // and lyrics twice. sendTrackAndLyrics' finally{} already
                    // guarantees the set can't wedge.
                    lastTrackUri = "";
                    sendPlayerState(true);
                    const item = Spicetify.Player.data?.item;
                    if (item?.uri) {
                        lastTrackUri = item.uri;
                        const posMs   = songPosition();
                        const durMs   = parseInt(item.metadata?.["duration"] || item.duration_ms || 0);
                        const playing = Spicetify.Player.isPlaying();
                        await sendTrackAndLyrics(item);
                        send({ type: "position", position_ms: posMs, duration_ms: durMs, is_playing: playing });
                        if (!playing) send({ type: "paused" });
                    }
                } else if (msg.type === "skip_track") {
                    Spicetify.Player.next();
                } else if (msg.type === "player") {
                    // Transport buttons in Statusify.
                    const P = Spicetify.Player;
                    if (msg.action === "next") P.next();
                    else if (msg.action === "prev") P.back();
                    else if (msg.action === "pause") P.pause();
                    else if (msg.action === "play") P.play();
                    else if (msg.action === "shuffle") callPlayer("toggleShuffle");
                    else if (msg.action === "repeat") callPlayer("toggleRepeat");
                    else if (msg.action === "like") callPlayer("toggleHeart");
                    else P.togglePlay();
                    setTimeout(reportState, 150);
                    // Heart/shuffle/repeat settle asynchronously; report the
                    // real values once they have, correcting the app's
                    // optimistic guess if the command didn't take.
                    setTimeout(() => sendPlayerState(true), 400);
                } else if (msg.type === "volume") {
                    const v = Number(msg.value);
                    if (Number.isFinite(v)) callPlayer("setVolume", Math.min(1, Math.max(0, v)));
                    setTimeout(() => sendPlayerState(true), 250);
                } else if (msg.type === "skip_to") {
                    // Jump to a queued track while keeping the play context.
                    // PlayerAPI.skipTo({uri, uid}) is what Spotify's own queue
                    // view uses; playUri is the context-losing last resort.
                    if (msg.uri) {
                        let done = false;
                        const api = Spicetify.Platform?.PlayerAPI;
                        if (typeof api?.skipTo === "function") {
                            try {
                                await api.skipTo({ uri: msg.uri, uid: msg.uid || undefined });
                                done = true;
                            } catch (e) { console.warn("[LyricsBridge] skipTo failed:", e?.message); }
                        }
                        if (!done && typeof Spicetify.Player.playUri === "function") {
                            try { await Spicetify.Player.playUri(msg.uri); } catch (e) {}
                        }
                        setTimeout(reportState, 300);
                    }
                } else if (msg.type === "seek") {
                    // Seek bar and clickable lyric lines in Statusify.
                    const ms = Math.max(0, parseInt(msg.position_ms || 0));
                    Spicetify.Player.seek(ms);
                    setTimeout(reportState, 120);
                } else if (msg.type === "skip_instrumental") {
                    // ── Skip instrumental: seek to the next lyric line ──
                    if (!currentLyrics || currentLyrics.mode !== "synced" || !currentLyrics.synced?.length) {
                        console.log("[LyricsBridge] Skip instrumental: no synced lyrics available");
                        return;
                    }
                    const posMs = songPosition();
                    // Find the first lyric line that starts AFTER the current position
                    const nextLine = currentLyrics.synced.find(line => line.startMs > posMs + 500);
                    if (nextLine) {
                        console.log(`[LyricsBridge] Skip instrumental: seeking from ${posMs}ms to ${nextLine.startMs}ms`);
                        Spicetify.Player.seek(nextLine.startMs);
                    } else {
                        console.log("[LyricsBridge] Skip instrumental: no next lyric found (might be near end of song)");
                    }
                }
            } catch(e) {}
        };

        ws.onclose = () => {
            ws = null;
            reconnectAttempt++;
            reconnectTimer = setTimeout(connect, Math.min(3000, 250 * 2 ** (reconnectAttempt - 1)));
        };

        ws.onerror = () => {
            if (ws) { ws.close(); ws = null; }
        };
    }

    function send(obj) {
        if (ws?.readyState === WebSocket.OPEN) {
            try { ws.send(JSON.stringify(obj)); } catch(e) {}
        }
    }

    function getAlbumArt(item) {
        const uri = item.metadata?.["image_url"]
                 || item.metadata?.["image_xlarge_url"]
                 || item.metadata?.["image_large_url"];
        if (uri?.startsWith("spotify:image:"))
            return `https://i.scdn.co/image/${uri.replace("spotify:image:", "")}`;
        return uri || item.album?.images?.[0]?.url || "";
    }

    // A lyric request that has not answered by then is abandoned. The color-lyrics
    // call used to hang ~30 s and the retry doubled it (a 'none' verdict ~66 s in).
    const COSMOS_TIMEOUT_MS = 5000;

    // CosmosAsync fails with "Resolver not found!" until Spotify's internal
    // request router has started. Every Spotify-fallback failure in the logs
    // hit within ~17 s of the bridge connecting, i.e. during Spotify's boot,
    // and a single 3 s retry gave up long before the router was ready. Treat
    // that error as "not ready yet" and keep waiting (up to ~30 s), dropping
    // out early if the user moves on to another track.
    const RESOLVER_WAIT_MS  = 30000;
    const RESOLVER_POLL_MS  = 1500;
    async function cosmosGetWhenReady(url, trackUri, quiet = false, signal = null) {
        const deadline = Date.now() + RESOLVER_WAIT_MS;
        let noted = false;
        for (;;) {
            if (signal?.aborted) return null;
            let timer;
            try {
                // One request that hangs is given up on; a quick "Resolver not
                // found" still falls through to the polling below. (A request
                // whose track has moved on cannot be cancelled, only ignored:
                // its answer is dropped below, and it is not asked again.)
                return await Promise.race([
                    Spicetify.CosmosAsync.get(url),
                    new Promise((_, rej) => {
                        timer = setTimeout(() => rej(Object.assign(new Error("color-lyrics request timed out"), { timedOut: true })), COSMOS_TIMEOUT_MS);
                    }),
                ]);
            } catch (e) {
                if (signal?.aborted) return null;
                if (!/Resolver not found/i.test(e?.message || "") || Date.now() >= deadline) throw e;
                if (!noted) {
                    noted = true;
                    if (!quiet)
                        send({ type: "lyrics_debug", message: "Spotify is still starting up — waiting to fetch its lyrics" });
                }
                await new Promise(r => setTimeout(r, RESOLVER_POLL_MS));
                // A prefetch (quiet) is for a track that isn't playing yet;
                // just give up rather than wait on a cold router.
                if (quiet || Spicetify.Player.data?.item?.uri !== trackUri) return null;
            } finally {
                clearTimeout(timer);
            }
        }
    }

    // `pass` is filled in for the caller: timedOut when the request hung.
    // `signal` ends the fetch when the track it is for is no longer playing.
    // quiet: a background prefetch, which writes no log lines.
    async function fetchSpotifyLyrics(trackUri, quiet = false, pass = {}, signal = null) {
        const trackId = trackUri.split(":").pop();
        const dbg = (m) => { if (!quiet) send({ type: "lyrics_debug", message: m }); };
        try {
            const res      = await cosmosGetWhenReady(
                `https://spclient.wg.spotify.com/color-lyrics/v2/track/${trackId}?format=json&market=from_token`,
                trackUri, quiet, signal
            );
            if (res === null) return null;   // track changed while we waited
            const lines    = res?.lyrics?.lines;
            const syncType = res?.lyrics?.syncType;
            if (!lines?.length) {
                dbg(`Spotify: no lyrics for ${trackId} (syncType: ${syncType || "none"})`);
                return null;
            }
            if (syncType === "LINE_SYNCED") {
                return {
                    mode:   "synced",
                    synced: lines
                        .map(l => {
                            const line = { startMs: parseInt(l.startTimeMs||0), words: (l.words||"").trim() };
                            // endTimeMs is usually "0" (unknown) on LINE_SYNCED.
                            const end = parseInt(l.endTimeMs||0);
                            if (end > line.startMs) line.endMs = end;
                            return line;
                        })
                        .filter(l => l.words && l.words !== "♪"),
                    plain: []
                };
            } else {
                return {
                    mode:   "plain",
                    synced: [],
                    plain:  lines.map(l => (l.words||"").trim()).filter(w => w && w !== "♪")
                };
            }
        } catch(e) {
            if (signal?.aborted) return null;
            if (e?.timedOut) pass.timedOut = true;
            dbg(`Spotify lyrics error: ${e.message}`);
            return null;
        }
    }

    // The tracks whose lyrics are being fetched right now, each with the
    // AbortController of its fetch: keeps a track from being fetched twice at
    // once, and lets a track change abandon the fetch of the track before it.
    // Every track change starts its fetch at once (songchange runs tick()), so
    // skipping through tracks would otherwise leave a color-lyrics request
    // running for every skipped song.
    const fetchingUris = new Map();

    function abandonStaleFetches(keepUri) {
        for (const [uri, ctl] of fetchingUris) {
            if (uri === keepUri) continue;
            ctl.abort();
            fetchingUris.delete(uri);
        }
    }

    // How many times to look for lyrics before giving up, and how long to wait
    // between tries: Spotify often isn't ready in the first few seconds after
    // startup.
    const LYRIC_ATTEMPTS  = 2;
    const LYRIC_RETRY_MS  = 3000;

    async function fetchLyricsOnce(trackUri, quiet = false, pass = {}, signal = null) {
        const lyrics = await fetchSpotifyLyrics(trackUri, quiet, pass, signal);
        return lyrics ? { lyrics, source: "Spotify" } : null;
    }

    async function sendTrackAndLyrics(item) {
        const trackUri = item.uri || "";
        if (!trackUri) return;

        // Guard against duplicate concurrent fetches for the same track.
        if (fetchingUris.has(trackUri)) {
            console.log("[LyricsBridge] Already fetching:", trackUri);
            return;
        }
        abandonStaleFetches(trackUri);
        const ctl = new AbortController();
        fetchingUris.set(trackUri, ctl);
        const abandoned = () => ctl.signal.aborted;

        try {
            const artist   = item.metadata?.["artist_name"] || item.artists?.map(a=>a.name).join(", ") || "";
            const title    = item.metadata?.["title"] || item.name || "";
            const albumArt = getAlbumArt(item);
            const durMs    = parseInt(item.metadata?.["duration"] || item.duration_ms || 0);

            // track_change is sent EXACTLY ONCE per call. The retry used to be
            // a recursive re-entry into this whole function, so a track whose
            // lyrics needed a second attempt emitted a second track_change —
            // and Statusify treats that as a brand new song: it counted twice
            // in the session stats and reset lyrics_mode/synced/plain back to
            // empty. The retry now loops over the lyric fetch alone.
            console.log("[LyricsBridge] Sending track_change:", title, "—", artist);
            send({ type: "track_change", artist, title, track_uri: trackUri,
                   album_art: albumArt, duration_ms: durMs,
                   album: item.metadata?.album_title || "" });
            sendQueue(true);
            sendPlayerState(false);   // liked differs per track

            let found = null;
            let attempts = 0;
            for (let attempt = 0; attempt < LYRIC_ATTEMPTS; attempt++) {
                if (attempt > 0) {
                    console.log(`[LyricsBridge] No lyrics yet, retrying in ${LYRIC_RETRY_MS}ms...`);
                    send({ type: "lyrics_debug",
                           message: `No lyrics for "${title}" — retrying in ${LYRIC_RETRY_MS / 1000}s` });
                    await new Promise(r => setTimeout(r, LYRIC_RETRY_MS));
                    // The user may have skipped on while we waited.
                    if (abandoned() || Spicetify.Player.data?.item?.uri !== trackUri) {
                        console.log("[LyricsBridge] Track changed during retry — abandoning");
                        return;
                    }
                }
                const pass = {};
                attempts++;
                found = await fetchLyricsOnce(trackUri, false, pass, ctl.signal);
                if (abandoned()) return;   // the track moved on: its lyrics are nobody's business now
                if (found) break;
                // The retry is for a Spotify that was not ready yet. A request
                // that hung is not that, and would only hang again.
                if (pass.timedOut) break;
            }

            if (!found) {
                send({ type: "lyrics_debug",
                       message: `No lyrics found for "${title}" after ${attempts} attempt${attempts === 1 ? "" : "s"}` });
            }

            // Store lyrics in memory for the skip_instrumental feature.
            currentLyrics = found ? found.lyrics : null;
            if (found) {
                console.log(`[LyricsBridge] Stored ${found.lyrics.synced?.length || 0} synced lyrics in memory`);
            }

            send({ type: "lyrics", track_uri: trackUri,
                   source: found ? found.source : "none",
                   ...(found ? found.lyrics : { mode: "none", synced: [], plain: [] }) });

            // Low-priority extras, only once this track's lyrics are out.
            if (Spicetify.Player.data?.item?.uri === trackUri) {
                schedulePrefetch();
                fetchBeats(trackUri);
            }
        } finally {
            // finally, so a throw anywhere above can't leave the URI wedged in
            // the map — which would block every future fetch for that track.
            // (Not if a newer fetch for the same URI has taken the entry.)
            if (fetchingUris.get(trackUri) === ctl) fetchingUris.delete(trackUri);
        }
    }

    // Position and play state right now, sent after a command so Statusify
    // doesn't wait for the next half-second tick to see the result.
    function reportState() {
        const item = Spicetify.Player.data?.item;
        if (!item) return;
        const durMs = parseInt(item.metadata?.["duration"] || item.duration_ms || 0);
        const playing = Spicetify.Player.isPlaying();
        send({ type: "position", position_ms: songPosition(),
               duration_ms: durMs, is_playing: playing });
        if (!playing) send({ type: "paused" });
        wasPlaying = playing;
    }

    let wasPlaying = true;

    // ── Player state (volume / shuffle / repeat / liked) ─────────
    // Spicetify.Player getters are synchronous and cheap, so they are polled
    // from tick() and only sent when something changed.
    function callPlayer(name, ...args) {
        try {
            const P = Spicetify.Player;
            return typeof P?.[name] === "function" ? P[name](...args) : undefined;
        } catch (e) { return undefined; }
    }

    function readPlayerState() {
        let volume = Number(callPlayer("getVolume"));
        if (!Number.isFinite(volume)) volume = 1;
        volume = Math.round(Math.min(1, Math.max(0, volume)) * 1000) / 1000;
        let repeat = parseInt(callPlayer("getRepeat"));
        if (!(repeat >= 0 && repeat <= 2)) repeat = 0;
        return { type: "player_state", volume,
                 shuffle: !!callPlayer("getShuffle"), repeat,
                 liked: !!callPlayer("getHeart") };
    }

    let lastPlayerStateSig = "";
    function sendPlayerState(force) {
        const st  = readPlayerState();
        const sig = JSON.stringify(st);
        if (!force && sig === lastPlayerStateSig) return;
        lastPlayerStateSig = sig;
        send(st);
    }

    // ── Queue ────────────────────────────────────────────────────
    // Spicetify exposes the upcoming tracks in (at least) three shapes,
    // depending on the Spotify version:
    //   Player.data.nextItems      — ProvidedTrack {uri, uid, metadata}
    //   Spicetify.Queue.nextTracks — {contextTrack: {uri, uid, metadata}}
    //   Platform.PlayerAPI internal queue state — {nextUp, queued}
    // Read whichever is there and normalise. Only synchronous reads: tick()
    // must stay cheap.
    const QUEUE_MAX = 10;

    function queueTrack(t) {
        const ct  = t?.contextTrack || t;
        const uri = ct?.uri || "";
        if (!uri.startsWith("spotify:") || uri.includes(":delimiter") || uri.startsWith("spotify:ad:"))
            return null;
        const md = ct.metadata || t.metadata || {};
        if (md.hidden === "true") return null;
        const artists = ct.artists || t.artists;
        const images  = ct.album?.images || ct.images || [];
        return {
            uri, uid: ct.uid || t.uid || "",
            title:  md.title || ct.name || "",
            artist: md.artist_name || (Array.isArray(artists) ? artists.map(a => a?.name).filter(Boolean).join(", ") : ""),
            album_art: getAlbumArt({ metadata: md, album: { images } }),
            duration_ms: parseInt(md.duration || ct.duration_ms || ct.duration?.milliseconds || 0) || 0,
        };
    }

    function readQueue() {
        const sources = [
            () => Spicetify.Player.data?.nextItems,
            () => Spicetify.Queue?.nextTracks,
            () => {
                const q = Spicetify.Platform?.PlayerAPI?._queue?._queueState;
                return q ? [...(q.queued || []), ...(q.nextUp || [])] : null;
            },
        ];
        for (const src of sources) {
            let raw = null;
            try { raw = src(); } catch (e) {}
            if (!Array.isArray(raw) || !raw.length) continue;
            const out = [];
            for (const t of raw) {
                const q = queueTrack(t);
                if (q) out.push(q);
                if (out.length >= QUEUE_MAX) break;
            }
            return out;
        }
        return [];
    }

    let lastQueueSig = "";
    function sendQueue(force) {
        const tracks = readQueue();
        const sig = tracks.map(t => t.uri + "|" + t.uid).join(",");
        if (!force && sig === lastQueueSig) return;
        const nextChanged = (tracks[0]?.uri || "") !== lastQueueSig.split("|")[0];
        lastQueueSig = sig;
        send({ type: "queue", tracks });
        // The user queued/reordered something mid-song: prefetch the new next.
        if (nextChanged && !force) schedulePrefetch();
    }

    // ── Next-track lyric prefetch ────────────────────────────────
    // After the current track's lyrics are out, quietly fetch the next queued
    // track's so Statusify can show them the instant it starts. One attempt
    // per URI; failures say nothing (the normal fetch runs anyway).
    const PREFETCH_DELAY_MS = 4000;
    const prefetchTried = new Set();
    let prefetchTimer = null;

    function schedulePrefetch() {
        clearTimeout(prefetchTimer);
        prefetchTimer = setTimeout(() => { prefetchNext().catch(() => {}); }, PREFETCH_DELAY_MS);
    }

    async function prefetchNext() {
        // Never compete with a real fetch for the playing track.
        if (fetchingUris.size) return;
        const cur  = Spicetify.Player.data?.item?.uri;
        const uri  = readQueue()[0]?.uri || "";
        if (!uri.startsWith("spotify:track:") || uri === cur || prefetchTried.has(uri)) return;
        prefetchTried.add(uri);
        if (prefetchTried.size > 200) prefetchTried.delete(prefetchTried.values().next().value);
        const found = await fetchLyricsOnce(uri, true);
        if (!found) return;
        send({ type: "lyrics_prefetch", track_uri: uri, source: found.source, ...found.lyrics });
    }

    // ── Beats ────────────────────────────────────────────────────
    // Spicetify.getAudioData() wraps Spotify's audio-analysis endpoint, which
    // is deprecated and usually fails. Try once per track, silently.
    const beatsTried = new Set();
    async function fetchBeats(trackUri) {
        if (typeof Spicetify.getAudioData !== "function" || beatsTried.has(trackUri)) return;
        beatsTried.add(trackUri);
        if (beatsTried.size > 200) beatsTried.delete(beatsTried.values().next().value);
        try {
            const d = await Spicetify.getAudioData(trackUri);
            const beats = (Array.isArray(d?.beats) ? d.beats : [])
                .map(b => Math.round(Number(b?.start) * 1000))
                .filter(Number.isFinite);
            if (!beats.length) return;
            send({ type: "beats", track_uri: trackUri, tempo: Number(d?.track?.tempo) || 0, beats });
        } catch (e) { /* expected: the endpoint is deprecated */ }
    }

    let tickCount = 0;

    async function tick() {
        // Queue and player state change without events we can rely on;
        // polling them every ~2 s is a handful of sync getter calls.
        if (++tickCount % 4 === 0) {
            try { sendQueue(false); sendPlayerState(false); } catch (e) {}
        }
        const data = Spicetify.Player.data;
        if (!data?.item) return;

        const item     = data.item;
        const trackUri = item.uri || "";
        const posMs    = songPosition();
        const durMs    = parseInt(item.metadata?.["duration"] || item.duration_ms || 0);
        const playing  = Spicetify.Player.isPlaying();

        if (!playing) {
            // "paused" once per pause, not every tick: each one made Statusify
            // close the play record and repaint. The position still goes out
            // (as not playing), so a seek while paused shows up.
            if (wasPlaying) send({ type: "paused" });
            wasPlaying = false;
            send({ type: "position", position_ms: posMs, duration_ms: durMs, is_playing: false });
            return;
        }
        wasPlaying = true;
        checkPosition();

        // New track (or just connected) — send full track+lyrics
        if (trackUri !== lastTrackUri) {
            lastTrackUri = trackUri;
            sendTrackAndLyrics(item);  // async, don't await so tick stays fast
        }

        send({ type: "position", position_ms: posMs, duration_ms: durMs, is_playing: playing });
    }

    setInterval(tick, 500);
    watchForFreezes();
    Spicetify.Player.addEventListener("songchange", () => {
        lastTrackUri = ""; currentLyrics = null;
        abandonStaleFetches(Spicetify.Player.data?.item?.uri);
        tick().catch(() => {});
    });
    // Both events come straight from Spotify's own player update (not a
    // timer), so a track change, pause or resume is reported at once instead
    // of on the next tick. The 500 ms interval stays as the heartbeat and
    // notices seeks, which have no event.
    Spicetify.Player.addEventListener("onplaypause", () => { tick().catch(() => {}); });
    connect();
})();