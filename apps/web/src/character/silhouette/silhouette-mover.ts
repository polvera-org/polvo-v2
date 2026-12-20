import type { CharacterState, Emotion } from "../contract.js";
import {
  mixSilhouetteEye,
  silhouetteEye,
  silhouetteEyeSize,
  silhouetteFace,
  type SilhouetteEye,
  type SilhouetteEyeName,
  type SilhouetteMotion,
} from "./frame.js";
import { silhouetteRandom, type SilhouetteSpec } from "./look.js";

/** Frames a second while it only bobs: enough for a slow bob, cheap for a page of them. */
export const SILHOUETTE_IDLE_FPS = 15;

/** Below this rendered size a live character keeps still eyes: no pointer, no depth. */
export const SILHOUETTE_DEPTH_FROM = 48;

const EMOTION_EYES: Readonly<Record<Emotion, SilhouetteEyeName>> = {
  happy: "happy",
  hello: "happy",
  done: "happy",
  failed: "sad",
  needs: "wide",
  sleeping: "closed",
  working: "low",
};

const BLINK_SECONDS = 0.17;

type XY = [number, number];
interface Spring {
  p: XY;
  v: XY;
}

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
const smoothstep = (x: number): number => x * x * (3 - 2 * x);

/** A damped spring toward `to`: `k` stiffness, `z` damping ratio (below 1 overshoots a little). */
function spring(s: Spring, to: readonly [number, number], dt: number, k: number, z: number): void {
  const c = 2 * Math.sqrt(k) * z;
  for (const i of [0, 1] as const) {
    s.v[i] += (k * (to[i] - s.p[i]) - c * s.v[i]) * dt;
    s.p[i] += s.v[i] * dt;
  }
}

/** What drives a frame besides the clock. */
export interface SilhouetteInput {
  state: CharacterState;
  emotion: Emotion | null;
  /** Seconds since the emotion was shown. */
  emotionAge: number;
  /** Voice level, 0..1. */
  level: number;
  /** A pointer to attend to, in the drawing's space, or null. */
  pointer: readonly [number, number] | null;
  /** Depth (eyes on a nearer layer) is allowed. */
  depth: boolean;
  /** A still pose (reduce motion): no blink, glance, bob or hop. */
  still: boolean;
}

export interface SilhouetteMover {
  /** Advance by `dt` seconds and return what to draw. */
  step(dt: number, input: SilhouetteInput): SilhouetteMotion;
  /**
   * Something is moving that needs every frame (a blink, a glance, a pointer, a voice, a feeling
   * arriving, a blend or a spring not yet at rest). False: only the slow bob, which can be drawn
   * at `SILHOUETTE_IDLE_FPS`.
   */
  readonly busy: boolean;
  /** The rendered size changed. */
  resize(px: number): void;
}

/**
 * The moving part, without a DOM: blinks, glances and the thinking look come from a generator
 * seeded with the agent's seed, so the same agent moves the same way on every run.
 */

class SilhouetteMoverEngine implements SilhouetteMover {
  private inner: SilhouetteMover;
  constructor(spec: SilhouetteSpec, px: number) {
    this.inner = (() => {
  const face = silhouetteFace(spec);
  const r = silhouetteRandom(`silhouette-live:${spec.seed}`);
  let size = silhouetteEyeSize(px, face.k * spec.eyes);
  const pose = (name: SilhouetteEyeName): [SilhouetteEye, SilhouetteEye] => [
    silhouetteEye(name, size.w, size.h, 0),
    silhouetteEye(name, size.w, size.h, 1),
  ];
  let eyes = pose("open");
  let t = 0;
  let mouth = 0;
  let blinkAt = 1.2 + r() * 2;
  let blinkT = -1;
  let glanceAt = 3 + r() * 4;
  let glanceUntil = 0;
  let glance: XY = [0, 0];
  let thinkSide = 1;
  let thinkAt = 0;
  let busy = true;
  const gaze: Spring = { p: [0, 0], v: [0, 0] };
  const body: Spring = { p: [0, 0], v: [0, 0] };
  const near: Spring = { p: [0, 0], v: [0, 0] };
  const [sx, sy] = face.safe;
  /* inside the face-safe ellipse */
  const safe = ([x, y]: readonly [number, number]): XY => {
    const k = Math.hypot(x / sx, y / sy);
    return k > 1 ? [x / k, y / k] : [x, y];
  };

  const moving = (s: Spring, to: readonly [number, number]): boolean =>
    Math.abs(s.v[0]) + Math.abs(s.v[1]) > 0.02 || Math.abs(s.p[0] - to[0]) + Math.abs(s.p[1] - to[1]) > 0.02;
  const apart = (a: SilhouetteEye, b: SilhouetteEye): boolean =>
    Math.abs(a.p0[0] - b.p0[0]) + Math.abs(a.p0[1] - b.p0[1]) + Math.abs(a.p1[1] - b.p1[1]) + Math.abs(a.sw - b.sw) > 0.02;

  return {
    get busy() {
      return busy;
    },
    resize(next) {
      size = silhouetteEyeSize(next, face.k * spec.eyes);
      eyes = pose("open");
    },
    step(dt, input) {
      t += dt;
      const { state, emotion, pointer } = input;
      const name: SilhouetteEyeName = emotion
        ? EMOTION_EYES[emotion]
        : state === "listening"
          ? "wide"
          : "open";
      const want = pose(name);
      const ease = 1 - Math.exp(-dt / 0.08);
      eyes = [mixSilhouetteEye(eyes[0], want[0], ease), mixSilhouetteEye(eyes[1], want[1], ease)];

      /* a blink now and then, sometimes two in a row, only while the eyes are open */
      let shown: [SilhouetteEye, SilhouetteEye] = eyes;
      if (!input.still && blinkT < 0 && t >= blinkAt && (name === "open" || name === "wide" || name === "low"))
        blinkT = 0;
      if (blinkT >= 0) {
        blinkT += dt;
        const shut = Math.sin(Math.PI * clamp(blinkT / BLINK_SECONDS, 0, 1));
        const closed = pose("closed");
        shown = [mixSilhouetteEye(eyes[0], closed[0], shut), mixSilhouetteEye(eyes[1], closed[1], shut)];
        if (blinkT >= BLINK_SECONDS) {
          blinkT = -1;
          blinkAt = t + (r() < 0.18 ? 0.25 : 2.4 + r() * 3.6);
        }
      }

      /* where to look: the pointer, else what the state or feeling looks at, else a glance */
      let look: XY = [0, 0];
      let depth = 0;
      let away: XY = [0, 0];
      if (pointer && input.depth) {
        const dx = pointer[0] - face.x;
        const dy = pointer[1] - face.y;
        const dist = Math.hypot(dx, dy) || 1;
        /* full on the character, none two widths away */
        depth = smoothstep(clamp(1 - (dist - 30) / 170, 0, 1));
        const reach = Math.min(1, dist / 45) * (0.45 + 0.55 * depth);
        look = [(dx / dist) * sx * reach, (dy / dist) * sy * reach];
        const d = Math.max(dist, 30);
        away = [-dx / d, -dy / d];
      } else if (emotion === "working") look = [0, sy * 0.6];
      else if (emotion === "failed" || emotion === "sleeping") look = [0, sy * 0.35];
      else if (state === "thinking" && !emotion) {
        if (t >= thinkAt) {
          thinkSide = -thinkSide;
          thinkAt = t + 2.6 + r() * 1.6;
        }
        look = [thinkSide * sx * 0.7, -sy * 0.75];
      } else if (!emotion && state === "idle" && !input.still) {
        if (t >= glanceAt) {
          glance = [(r() - 0.5) * 1.4 * sx, (r() - 0.5) * 0.8 * sy];
          glanceUntil = t + 0.9 + r() * 1.2;
          glanceAt = glanceUntil + 3 + r() * 4;
        }
        if (t < glanceUntil) look = glance;
      }
      const gazeTo = safe(look);
      const bodyTo: XY = [away[0] * depth * 2.6, away[1] * depth * 1.8];
      spring(gaze, gazeTo, dt, 160, 0.7);
      spring(near, [depth, 0], dt, 90, 0.75);
      spring(body, bodyTo, dt, 110, 0.55);

      /* the mouth opens fast with the voice and closes more slowly */
      const open = state === "talking" && !emotion ? input.level : 0;
      mouth += (open - mouth) * (1 - Math.exp(-dt / (open > mouth ? 0.035 : 0.11)));
      if (mouth < 0.001) mouth = 0;

      let bob: number;
      let tilt: number;
      if (emotion === "sleeping") {
        bob = 1.2 + Math.sin((t * 2 * Math.PI) / 5) * 1.3;
        tilt = 0;
      } else if (emotion === "failed") {
        bob = 2;
        tilt = -3;
      } else if (input.still) {
        bob = 0;
        tilt = 0;
      } else {
        bob = Math.sin((t * 2 * Math.PI) / 3.4) * 1.1;
        tilt = Math.sin((t * 2 * Math.PI) / 7.1) * 1.3;
      }
      if (input.still && emotion === "sleeping") bob = 1.2;
      if (!input.still && (emotion === "hello" || emotion === "happy" || emotion === "done")) {
        /* a little hop and wiggle when the feeling arrives, then calm */
        const fade = Math.exp(-input.emotionAge * 2.2);
        bob -= Math.abs(Math.sin(input.emotionAge * 9)) * 4 * fade;
        tilt += Math.sin(input.emotionAge * 11) * 5 * fade;
      }
      if (!emotion && state === "thinking") tilt += 3.5;
      if (!emotion && state === "listening") tilt -= 2;
      if (!emotion && state === "talking") bob -= mouth * 1.2;

      busy =
        !input.still &&
        (pointer !== null ||
          open > 0 ||
          mouth > 0 ||
          blinkT >= 0 ||
          t < glanceUntil + 0.4 ||
          (emotion !== null && input.emotionAge < 1.6) ||
          moving(gaze, gazeTo) ||
          moving(body, bodyTo) ||
          moving(near, [depth, 0]) ||
          apart(eyes[0], want[0]));

      /* the eyes, relative to the body, stay in the safe zone; the body carries them along */
      const rel = safe([gaze.p[0] - body.p[0] * 0.4, gaze.p[1] - body.p[1] * 0.4]);
      return {
        eyes: shown,
        gaze: [rel[0] + body.p[0], rel[1] + body.p[1]],
        mouth,
        bob,
        tilt,
        body: { dx: body.p[0], dy: body.p[1], skew: -body.p[0] * 1.6 },
        faceScale: 1 + near.p[0] * 0.07,
      };
    },
  };
    })();
  }
  get busy() {
    return this.inner.busy;
  }
  resize(px: number) {
    this.inner.resize(px);
  }
  step(dt: number, input: SilhouetteInput) {
    return this.inner.step(dt, input);
  }
}

export function createSilhouetteMover(spec: SilhouetteSpec, px: number): SilhouetteMover {
  return new SilhouetteMoverEngine(spec, px);
}
