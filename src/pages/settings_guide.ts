// The steps of the setup guide and which of them are done, kept free of the
// DOM and of imports so they are testable on their own
// (tests/settings_guide.test.mjs, run with `node --test`).

export type Player = "spotify" | "pear" | "ytmdesktop";
export type Step = {
  title: string;
  text: string;
  done: boolean;
  /** A download page that belongs to the step. */
  link?: { text: string; url: string };
};
export type GuideState = {
  /** Spotify is connected through Spicetify. */
  spotify: boolean;
  /** extras.ytmusic.status: off | searching | locked | waiting | denied | connected */
  ytmusic: string;
  /** The app that status is about: "" | pear | ytmdesktop */
  app: string;
  /** What ytmdesktop shows while it asks. */
  code: string;
  /** Uri of the song Statusify is following, or "". */
  uri: string;
  linux: boolean;
};

export const PEAR_URL = "https://github.com/pear-devs/pear-desktop/releases/latest";
export const YTMD_URL = "https://github.com/ytmdesktop/ytmdesktop/releases/latest";
export const SPOTIFY_URL = "https://www.spotify.com/download/";
export const SPICETIFY_URL = "https://spicetify.app/";

export const isYtMusic = (uri: string) => uri.startsWith("ytmusic:");

/** A later step that is done means the ones before it are too. */
function settle(steps: Step[]): Step[] {
  let last = -1;
  steps.forEach((s, i) => s.done && (last = i));
  return steps.map((s, i) => ({ ...s, done: i <= last }));
}

export function guideSteps(player: Player, s: GuideState): Step[] {
  if (player === "ytmdesktop") {
    const mine = s.app === "ytmdesktop" ? s.ytmusic : "";
    const answered = mine === "connected";
    const open = answered || mine === "waiting" || mine === "denied";
    return settle([
      {
        title: "Install YouTube Music Desktop App and open it",
        text: "A free app made by the community. YouTube Music in a browser doesn't work.",
        done: open || mine === "locked",
        link: { text: "Download it ↗", url: YTMD_URL },
      },
      { title: "Turn on its Companion server", text: "In that app: Settings (the gear at the top), Integrations, Companion server.", done: open || mine === "locked" },
      { title: "Turn on Enable companion authorization", text: "It's right under the Companion server switch. Then wait a few seconds.", done: open },
      {
        title: "Press Allow",
        text: mine === "waiting" && s.code ? `The app asks about Statusify and shows the code ${s.code}. You have 30 seconds.` : "The app asks whether Statusify may connect. You have 30 seconds.",
        done: answered,
      },
      { title: "Play a song", text: "Your status appears on Discord by itself.", done: answered && isYtMusic(s.uri) },
    ]);
  }
  if (player === "pear") {
    const mine = s.app === "pear" ? s.ytmusic : "";
    const answered = mine === "connected";
    const found = answered || mine === "waiting" || mine === "denied";
    return settle([
      {
        title: "Install Pear Desktop and open it",
        text: "YouTube Music has no desktop app of its own. Pear Desktop is a free one, made by the community. YouTube Music in a browser doesn't work.",
        done: found,
        link: { text: "Download Pear Desktop ↗", url: PEAR_URL },
      },
      { title: "Turn on its API Server", text: "In Pear Desktop's menu, click Plugins, then API Server.", done: found },
      { title: "Press Allow", text: "Pear Desktop asks whether Statusify may connect.", done: answered },
      { title: "Play a song", text: "Your status appears on Discord by itself.", done: answered && isYtMusic(s.uri) },
    ]);
  }
  const steps: Step[] = [
    {
      title: "Install Spotify and log in",
      text: s.linux ? "You need the desktop app, not the web player." : "You need the desktop app from spotify.com, not the one from the Microsoft Store.",
      done: false,
      link: { text: "Download Spotify ↗", url: SPOTIFY_URL },
    },
  ];
  if (s.linux) {
    steps.push({
      title: "Install Spicetify",
      text: "The free tool that lets Statusify read the lyrics from Spotify.",
      done: false,
      link: { text: "Get Spicetify ↗", url: SPICETIFY_URL },
    });
  }
  steps.push(
    {
      title: "Press Set up below",
      text: s.linux
        ? "A terminal opens and shows the progress. Spotify restarts once."
        : "A window opens and does the rest, including installing the free tool Spicetify. Spotify restarts once.",
      done: s.spotify,
    },
    {
      title: "Play a song",
      text: "Your status appears on Discord by itself. Is Spotify linked to your Discord? Turn off \"Display Spotify as your status\" in Discord's settings, under Connections, or it can cover your lyrics.",
      done: s.spotify && s.uri !== "" && !isYtMusic(s.uri),
    },
  );
  return settle(steps);
}

/** The line under the steps: what is happening now. */
export function guideStatus(player: Player, s: GuideState, setupStarted: boolean): string {
  const steps = guideSteps(player, s);
  if (steps.every((x) => x.done)) return "All set. You can close this.";
  if (player !== "spotify") {
    const name = player === "pear" ? "Pear Desktop" : "YouTube Music Desktop App";
    const mine = s.app === player ? s.ytmusic : "";
    if (mine === "connected") return "Connected. Now play a song.";
    if (mine === "waiting") return `Found ${name}. Press Allow there.`;
    if (mine === "denied") return `${name} didn't allow it. Press Ask again, then Allow.`;
    if (mine === "locked") return "Found it. Now turn on Enable companion authorization.";
    return `Looking for ${name}…`;
  }
  if (s.spotify) return "Connected. Now play a song.";
  return setupStarted ? "Setup is running. Follow the window that opened." : "";
}
