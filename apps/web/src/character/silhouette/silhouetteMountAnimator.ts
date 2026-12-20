import { SILHOUETTE_IDLE_FPS, type SilhouetteInput, type SilhouetteMover } from "./silhouette-mover.js";
import { paintSilhouette, silhouetteParts, type SilhouetteNodes } from "./frame.js";
import type { SilhouetteSpec } from "./look.js";

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));

/** A still frame for a reduced-motion pose: long enough for every blend to land. */
const SETTLE = [0.5, 0.5, 0.5, 0.5] as const;

export function createSilhouetteMountAnimator({
  el,
  doc,
  spec,
  px,
  mover,
  nodes,
  query,
  getState,
}: {
  el: HTMLElement;
  doc: Document;
  spec: SilhouetteSpec;
  px: number;
  mover: SilhouetteMover;
  nodes: SilhouetteNodes;
  query: MediaQueryList | null;
  getState: () => {
    still: boolean;
    input: () => SilhouetteInput;
    tick: (dt: number) => void;
    onStillChange: (still: boolean) => void;
    disposed: () => boolean;
  };
}) {
  let visible = true;
  let timer: ReturnType<typeof setTimeout> | 0 = 0;
  let frame = 0;
  let last: number | null = null;

  const draw = (dt: number) => {
    const state = getState();
    state.tick(dt);
    paintSilhouette(nodes, silhouetteParts(spec, px, mover.step(dt, state.input())));
  };
  const settle = () => {
    for (const dt of SETTLE) draw(dt);
  };
  const hidden = () => doc.hidden === true;
  const halt = () => {
    if (frame) cancelAnimationFrame(frame);
    if (timer) clearTimeout(timer);
    frame = 0;
    timer = 0;
    last = null;
  };
  const tick = (now: number) => {
    frame = 0;
    const { still, disposed } = getState();
    if (disposed() || still || !visible || hidden()) {
      last = null;
      return;
    }
    const dt = last === null ? 1 / 60 : clamp((now - last) / 1000, 0, 0.1);
    last = now;
    draw(dt);
    if (mover.busy) frame = requestAnimationFrame(tick);
    else
      timer = setTimeout(() => {
        timer = 0;
        frame = requestAnimationFrame(tick);
      }, 1000 / SILHOUETTE_IDLE_FPS);
  };
  const wake = () => {
    const { still, disposed } = getState();
    if (disposed() || still || !visible || hidden()) return;
    if (timer) {
      clearTimeout(timer);
      timer = 0;
    }
    if (!frame) frame = requestAnimationFrame(tick);
  };
  const run = () => {
    if (getState().disposed()) return;
    if (getState().still) {
      halt();
      settle();
    } else wake();
  };
  const onMotion = () => {
    getState().onStillChange(Boolean(query?.matches));
    run();
  };
  const onTab = () => {
    if (hidden()) halt();
    else wake();
  };
  query?.addEventListener("change", onMotion);
  doc.addEventListener("visibilitychange", onTab);
  const seen =
    typeof IntersectionObserver === "undefined"
      ? null
      : new IntersectionObserver(
          (changes) => {
            const latest = changes[changes.length - 1];
            if (!latest) return;
            visible = latest.isIntersecting;
            if (visible) wake();
            else halt();
          },
          { rootMargin: "80px" },
        );
  seen?.observe(el);
  run();

  return { wake, halt, settle, onMotion, onTab, seen, disposeListeners: () => {
    query?.removeEventListener("change", onMotion);
    doc.removeEventListener("visibilitychange", onTab);
    seen?.disconnect();
  } };
}
