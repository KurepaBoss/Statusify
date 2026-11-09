// Dragging the mini player and the overlay when they are Wayland layer-shell
// surfaces (extras.windows.layer, see src-tauri/src/layer.rs).
//
// Nothing drags a layer surface for the page: there is no native move for
// one, and it cannot learn where the pointer is on the screen. So for the
// length of a drag the backend stretches the surface over its whole output
// (drag_begin) and the page moves `root` inside it, which costs no round trip
// per frame; on the drop the surface shrinks back around where `root` ended
// up (drag_end).
//
// The surface changes size twice, and each time there are a few frames where
// the old picture would show at the new size. `root` is hidden across both,
// so the worst that is seen is a blink.
import { call } from "./api";

type Spot = { x: number; y: number; w: number; h: number; mw: number; mh: number };
type Drag = {
  /** Where on `root` it was grabbed. */
  gx: number;
  gy: number;
  /** The surface before the drag, from the backend. */
  spot: Spot | null;
  /** The surface has grown to the output. */
  grown: boolean;
  x: number;
  y: number;
  /** The last pointer position seen, in output px (valid once grown). */
  px: number | null;
  py: number | null;
  ending: boolean;
  ready: () => void;
  whenReady: Promise<void>;
};

const frames = (n: number) =>
  new Promise<void>((done) => {
    const step = () => (n-- > 0 ? requestAnimationFrame(step) : done());
    step();
  });

/**
 * Wire a layer drag for `root`. Call the returned `begin` with where the
 * press that became a drag landed (so that point stays under the pointer); `onEnd` runs once the surface is
 * back to its own size at the new spot.
 */
export function layerDrag(root: HTMLElement, label: "mini" | "overlay", onEnd?: () => void): { begin: (at: { clientX: number; clientY: number }) => void; active: () => boolean } {
  let d: Drag | null = null;
  const saved = { inset: "", left: "", top: "", width: "", height: "", visibility: "" };

  const move = () => {
    if (!d?.spot || !d.grown) return;
    if (d.px !== null && d.py !== null) {
      d.x = Math.min(Math.max(0, d.px - d.gx), Math.max(0, d.spot.mw - d.spot.w));
      d.y = Math.min(Math.max(0, d.py - d.gy), Math.max(0, d.spot.mh - d.spot.h));
    }
    root.style.left = `${d.x}px`;
    root.style.top = `${d.y}px`;
  };

  /** Both the backend's answer and the bigger surface are here: show `root` where it was. */
  const maybeShow = () => {
    if (!d?.spot || !d.grown || d.ending) return;
    move();
    root.style.visibility = saved.visibility;
    d.ready();
  };

  const restore = () => {
    root.style.inset = saved.inset;
    root.style.left = saved.left;
    root.style.top = saved.top;
    root.style.width = saved.width;
    root.style.height = saved.height;
    root.style.visibility = saved.visibility;
  };

  const finish = () => {
    if (!d) return;
    d = null;
    restore();
    onEnd?.();
  };

  const end = async () => {
    const drag = d;
    if (!drag || drag.ending) return;
    // A flick can let go before the surface has grown; wait for it, briefly.
    await Promise.race([drag.whenReady, new Promise((r) => setTimeout(r, 500))]);
    if (d !== drag) return;
    drag.ending = true;
    root.style.visibility = "hidden";
    await frames(2);
    try {
      await call("windows", "drag_end", { label, x: Math.round(drag.x), y: Math.round(drag.y) });
    } catch (e) {
      console.error("drag_end failed", e);
    }
    // The resize listener finishes it; this is for a resize that never comes.
    window.setTimeout(() => d === drag && finish(), 400);
  };

  window.addEventListener("resize", () => {
    if (!d) return;
    const base = d.spot?.w ?? parseFloat(root.style.width) ?? 0;
    if (d.ending) {
      if (window.innerWidth <= base + 2 || !d.grown) finish();
    } else if (window.innerWidth > base + 2) {
      d.grown = true;
      maybeShow();
    }
  });
  window.addEventListener("pointermove", (e) => {
    if (!d || d.ending) return;
    if (!(e.buttons & 1)) return void end();
    if (!d.grown) return; // still in the small surface's coordinates
    d.px = e.clientX;
    d.py = e.clientY;
    move();
  });
  window.addEventListener("pointerup", () => void end());
  window.addEventListener("pointercancel", () => void end());

  const begin = (e: { clientX: number; clientY: number }) => {
    if (d) return;
    let ready = () => {};
    const whenReady = new Promise<void>((r) => (ready = r));
    const box = root.getBoundingClientRect();
    d = { gx: e.clientX - box.left, gy: e.clientY - box.top, spot: null, grown: false, x: 0, y: 0, px: null, py: null, ending: false, ready, whenReady };
    const drag = d;
    for (const k of Object.keys(saved) as (keyof typeof saved)[]) saved[k] = root.style[k];
    // Keep its size when the window around it grows, and stay out of sight until it has.
    root.style.inset = "auto";
    root.style.left = "0px";
    root.style.top = "0px";
    root.style.width = `${box.width}px`;
    root.style.height = `${box.height}px`;
    root.style.visibility = "hidden";
    void frames(2).then(async () => {
      if (d !== drag) return;
      try {
        const spot = await call<Spot>("windows", "drag_begin", { label });
        if (d !== drag) return;
        drag.spot = spot;
        drag.x = spot.x;
        drag.y = spot.y;
        if (window.innerWidth > spot.w + 2) drag.grown = true;
        maybeShow();
      } catch (err) {
        console.error("drag_begin failed", err);
        if (d === drag) finish();
      }
    });
  };

  return { begin, active: () => !!d };
}
