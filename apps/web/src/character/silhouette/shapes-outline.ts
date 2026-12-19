import { at, type Loop, type SilhouettePoint, type XY } from "./shapes-geometry.js";
import { SILHOUETTE_SHAPE_TABLE, type SilhouetteShapeId } from "./shapes-catalog.js";

export { isSilhouetteShape } from "./shapes-catalog.js";

const fmt = (n: number): string => String(Math.round(n * 100) / 100);

/** A small, smooth, seeded wobble: neighbouring points move together, so edges stay calm. */
function wobble(loops: Loop[], w: number): Loop[] {
  const amp = 0.6;
  const [s1, s2, s3, s4] = [w * 6.28, w * 11.3, w * 17.1, w * 23.9];
  return loops.map((loop) =>
    loop.map((p): SilhouettePoint => {
      const [x, y] = p;
      const nx = x + amp * Math.sin(0.09 * y + s1) * Math.cos(0.07 * x + s2);
      const ny = y + amp * Math.sin(0.08 * x + s3) * Math.cos(0.1 * y + s4);
      return p.length === 3 ? [nx, ny, p[2]] : [nx, ny];
    }),
  );
}

/**
 * A loop as a rounded polygon: each corner is a quadratic with the point as its control, from
 * part-way along the edge before to part-way along the edge after. It never overshoots.
 */
function rounded(loop: Loop): string {
  const toward = (a: SilhouettePoint, b: SilhouettePoint, t: number): XY => [
    a[0] + (b[0] - a[0]) * t,
    a[1] + (b[1] - a[1]) * t,
  ];
  let d = "";
  for (let i = 0; i < loop.length; i++) {
    const cur = at(loop, i);
    const k = (cur.length === 3 ? cur[2] : 1) * 0.5;
    const a = toward(cur, at(loop, i - 1), k);
    const b = toward(cur, at(loop, i + 1), k);
    d += `${i ? "L" : "M"}${fmt(a[0])} ${fmt(a[1])}Q${fmt(cur[0])} ${fmt(cur[1])} ${fmt(b[0])} ${fmt(b[1])}`;
  }
  return `${d}Z`;
}

const outlines = new Map<string, string>();

/** The path data of a shape with its wobble (0..1). Cached: a shape is drawn the same every frame. */
export function silhouetteOutline(shape: SilhouetteShapeId, wobbleSeed: number): string {
  const key = `${shape}:${wobbleSeed}`;
  let d = outlines.get(key);
  if (d === undefined) {
    d = wobble(SILHOUETTE_SHAPE_TABLE[shape].loops(), wobbleSeed).map(rounded).join("");
    if (outlines.size > 256) outlines.clear();
    outlines.set(key, d);
  }
  return d;
}