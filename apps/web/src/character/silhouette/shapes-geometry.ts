/*
 * The `silhouette` style's shapes: familiar things (a ghost, an egg, a mug...) drawn as one flat
 * outline each, in the drawing's 100 x 100 space with y down. Pure: no DOM and no colours.
 *
 * A shape is a few closed loops of points. Loops wound the same way add up (a bunny is a head and
 * two ears); a loop wound the other way cuts a hole (the mug's handle). Each loop is drawn as a
 * rounded polygon, after a small seeded wobble, so every agent's outline is a little hand-drawn and
 * a little its own. `face` says where the two eyes sit on the shape and how far they may move.
 */

/** A point; the third number, when there, below 1 keeps that corner tighter. */
export type SilhouettePoint = readonly [number, number] | readonly [number, number, number];
export type Loop = SilhouettePoint[];

export interface SilhouetteFace {
  /** Between the eyes. */
  x: number;
  y: number;
  /** Half the distance between the eyes, at the eyes' smallest size. */
  gap: number;
  /** Eye size on this shape, 1 = the usual. */
  k: number;
  /** How far (x, y) the eyes may move from rest and stay on the body. */
  safe: readonly [number, number];
}

export interface SilhouetteShape {
  name: string;
  loops(): Loop[];
  face: SilhouetteFace;
}

/* ------------------------------------------------------------------ */
/* Building blocks                                                     */
/* ------------------------------------------------------------------ */

export const at = (p: Loop, i: number): SilhouettePoint => p[((i % p.length) + p.length) % p.length]!;

function area(p: Loop): number {
  let a = 0;
  for (let i = 0; i < p.length; i++) {
    const [x0, y0] = at(p, i);
    const [x1, y1] = at(p, i + 1);
    a += x0 * y1 - x1 * y0;
  }
  return a / 2;
}

/** A loop that adds to the shape (clockwise on screen). */
export const solid = (p: Loop): Loop => (area(p) >= 0 ? p : [...p].reverse());
/** A loop that cuts a hole. */
export const hole = (p: Loop): Loop => (area(p) <= 0 ? p : [...p].reverse());

function rotate(x: number, y: number, cx: number, cy: number, deg: number): SilhouettePoint {
  const r = (deg * Math.PI) / 180;
  const c = Math.cos(r);
  const s = Math.sin(r);
  return [cx + (x - cx) * c - (y - cy) * s, cy + (x - cx) * s + (y - cy) * c];
}

export function ellipse(cx: number, cy: number, rx: number, ry: number, n = 14): Loop {
  const p: Loop = [];
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2;
    p.push(rotate(cx + rx * Math.cos(a), cy + ry * Math.sin(a), cx, cy, 0));
  }
  return solid(p);
}

export function roundRect(x0: number, y0: number, x1: number, y1: number, r: number, n = 3): Loop {
  const p: Loop = [];
  const corners = [
    [x1 - r, y0 + r, -90],
    [x1 - r, y1 - r, 0],
    [x0 + r, y1 - r, 90],
    [x0 + r, y0 + r, 180],
  ] as const;
  for (const [cx, cy, a0] of corners) {
    for (let i = 0; i <= n; i++) {
      const a = ((a0 + (90 * i) / n) * Math.PI) / 180;
      p.push([cx + r * Math.cos(a), cy + r * Math.sin(a)]);
    }
  }
  return solid(p);
}

export type XY = readonly [number, number];

/** A tube along a quadratic centre line from `a` to `c`, `w0` wide at the start and `w1` at the end. */
export function tube(a: XY, b: XY, c: XY, w0: number, w1: number, n = 6): Loop {
  const pt = (t: number): XY => [
    (1 - t) ** 2 * a[0] + 2 * (1 - t) * t * b[0] + t * t * c[0],
    (1 - t) ** 2 * a[1] + 2 * (1 - t) * t * b[1] + t * t * c[1],
  ];
  const dir = (p: XY, q: XY): XY => {
    const dx = p[0] - q[0];
    const dy = p[1] - q[1];
    const d = Math.hypot(dx, dy) || 1;
    return [dx / d, dy / d];
  };
  const left: SilhouettePoint[] = [];
  const right: SilhouettePoint[] = [];
  for (let i = 0; i <= n; i++) {
    const t = i / n;
    const p = pt(t);
    const [dx, dy] = dir(pt(Math.min(1, t + 0.01)), pt(Math.max(0, t - 0.01)));
    const w = (w0 + (w1 - w0) * t) / 2;
    left.push([p[0] - dy * w, p[1] + dx * w]);
    right.push([p[0] + dy * w, p[1] - dx * w]);
  }
  const end = pt(1);
  const start = pt(0);
  const de = dir(end, pt(0.97));
  const ds = dir(start, pt(0.03));
  return solid([
    [start[0] + ds[0] * w0 * 0.5, start[1] + ds[1] * w0 * 0.5],
    ...left,
    [end[0] + de[0] * w1 * 0.5, end[1] + de[1] * w1 * 0.5],
    ...right.reverse(),
  ]);
}

/* ------------------------------------------------------------------ */
/* The shapes                                                          */
/* ------------------------------------------------------------------ */

