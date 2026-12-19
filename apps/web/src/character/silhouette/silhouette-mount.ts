import type { CharacterHandle, CharacterState, Emotion, Look } from "../contract.js";
import { isCharacterState, isEmotion } from "../contract.js";
import { collectSilhouetteNodes, silhouetteSvgMarkup } from "./frame.js";
import { silhouetteSpecOfLook } from "./look.js";
import { createSilhouetteMover, SILHOUETTE_DEPTH_FROM } from "./silhouette-mover.js";
import { createSilhouetteMountAnimator } from "./silhouetteMountAnimator.js";

const REDUCED_MOTION = "(prefers-reduced-motion: reduce)";

function motionQuery(): MediaQueryList | null {
  return typeof window !== "undefined" && typeof window.matchMedia === "function"
    ? window.matchMedia(REDUCED_MOTION)
    : null;
}

/** The rendered size of an element. Not laid out yet (0 px): drawn as large. */
function sizeOf(el: HTMLElement): number {
  const px = Math.min(el.clientWidth, el.clientHeight) || el.clientWidth || el.clientHeight;
  return px > 0 ? px : 160;
}

export function mountSilhouette(el: HTMLElement, look: Look): CharacterHandle {
  const spec = silhouetteSpecOfLook(look);
  let px = sizeOf(el);
  const mover = createSilhouetteMover(spec, px);
  const holder = el.ownerDocument.createElement("div");
  holder.innerHTML = silhouetteSvgMarkup(spec, px);
  const svg = holder.firstElementChild as SVGSVGElement;
  el.appendChild(svg);
  const nodes = collectSilhouetteNodes(svg)!;

  const query = motionQuery();
  let still = Boolean(query?.matches);
  let state: CharacterState = "idle";
  let emotion: Emotion | null = null;
  let emotionAt = 0;
  let clock = 0;
  let level = 0;
  let pointer: readonly [number, number] | null = null;
  let disposed = false;

  const animator = createSilhouetteMountAnimator({
    el,
    doc: el.ownerDocument,
    spec,
    px,
    mover,
    nodes,
    query,
    getState: () => ({
      still,
      disposed: () => disposed,
      tick: (dt) => {
        clock += dt;
      },
      onStillChange: (next) => {
        still = next;
      },
      input: () => ({
        state,
        emotion,
        emotionAge: clock - emotionAt,
        level: still ? 0 : level,
        pointer: still ? null : pointer,
        depth: !still && px >= SILHOUETTE_DEPTH_FROM,
        still,
      }),
    }),
  });

  return {
    setState(next) {
      if (disposed || !isCharacterState(next)) return;
      state = next;
      if (still) animator.settle();
      else animator.wake();
    },
    express(next, strength) {
      if (disposed || !isEmotion(next)) return;
      emotion = Number.isFinite(strength) && strength > 0 ? next : null;
      emotionAt = clock;
      if (still) animator.settle();
      else animator.wake();
    },
    setLevel(next) {
      if (disposed) return;
      level = next > 1 ? 1 : next > 0 ? next : 0;
      if (level > 0) animator.wake();
    },
    attend(point) {
      if (disposed) return;
      pointer =
        point && Number.isFinite(point[0]) && Number.isFinite(point[1]) ? [point[0], point[1]] : null;
      animator.wake();
    },
    resize() {
      if (disposed) return;
      const next = sizeOf(el);
      if (next === px) return;
      px = next;
      mover.resize(px);
      if (still) animator.settle();
      else animator.wake();
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      animator.disposeListeners();
      animator.halt();
      svg.remove();
    },
  };
}