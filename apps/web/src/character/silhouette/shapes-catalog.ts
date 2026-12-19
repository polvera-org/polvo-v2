import {
  ellipse,
  hole,
  roundRect,
  solid,
  tube,
  type Loop,
  type SilhouettePoint,
  type SilhouetteShape,
} from "./shapes-geometry.js";

export const SILHOUETTE_SHAPES = [
  "ghost",
  "egg",
  "mug",
  "cloud",
  "bunny",
  "sprout",
  "bubble",
  "octopus",
  "cat",
  "bear",
  "mushroom",
  "acorn",
  "star",
  "drop",
  "cactus",
  "heart",
  "brain",
  "crab",
] as const;

export type SilhouetteShapeId = (typeof SILHOUETTE_SHAPES)[number];

export const SILHOUETTE_SHAPE_TABLE: Readonly<Record<SilhouetteShapeId, SilhouetteShape>> = {
  ghost: {
    name: "Ghost",
    loops: () => {
      const dome: SilhouettePoint[] = [];
      for (let i = 0; i <= 8; i++) {
        const a = Math.PI + (i / 8) * Math.PI;
        dome.push([50 + 29.5 * Math.cos(a), 44 + 30 * Math.sin(a)]);
      }
      return [
        solid([
          [21, 84],
          [20.5, 62],
          ...dome,
          [79.5, 62],
          [79, 84],
          [73.5, 88.5],
          [67.5, 86],
          [62, 79.5, 0.3],
          [56, 86],
          [50, 88.5],
          [44, 86],
          [38, 79.5, 0.3],
          [32.5, 86],
          [26.5, 88.5],
        ]),
      ];
    },
    face: { x: 50, y: 45, gap: 10, k: 1, safe: [10, 9] },
  },
  egg: {
    name: "Egg",
    loops: () => {
      const p: Loop = [];
      for (let i = 0; i < 16; i++) {
        const a = (i / 16) * Math.PI * 2;
        const s = Math.sin(a);
        p.push([50 + 31 * Math.cos(a) * (1 + 0.13 * s), 53 + 37 * s]);
      }
      return [solid(p)];
    },
    face: { x: 50, y: 58, gap: 10, k: 1, safe: [11, 9] },
  },
  mug: {
    name: "Mug",
    loops: () => [
      roundRect(15, 28, 64, 86, 9),
      ellipse(66, 55, 17, 17),
      hole(ellipse(70, 55.5, 7, 8.5, 12)),
    ],
    face: { x: 39.5, y: 55, gap: 9.5, k: 0.96, safe: [9, 11] },
  },
  cloud: {
    name: "Cloud",
    loops: () => [
      ellipse(31, 58, 17, 16),
      ellipse(52, 44, 22, 21),
      ellipse(72, 57, 16, 15.5),
      roundRect(16, 54, 86, 76, 11),
    ],
    face: { x: 51, y: 59, gap: 10, k: 0.96, safe: [12, 6] },
  },
  bunny: {
    name: "Bunny",
    loops: () => [
      ellipse(50, 65, 32, 23),
      tube([38, 50], [32, 30], [36, 11], 15, 14),
      tube([62, 50], [68, 30], [64, 11], 15, 14),
    ],
    face: { x: 50, y: 66, gap: 10.5, k: 1, safe: [13, 7] },
  },
  sprout: {
    name: "Sprout",
    loops: () => [
      solid([
        [22, 49, 0.4],
        [78, 49, 0.4],
        [78, 59, 0.4],
        [73, 59],
        [68, 88, 0.5],
        [32, 88, 0.5],
        [27, 59],
        [22, 59, 0.4],
      ]),
      tube([50, 52], [49, 38], [51, 26], 6, 5.5),
      solid([
        [51, 31, 0.2],
        [44, 20],
        [32, 15],
        [21, 18, 0.3],
        [27, 28],
        [38, 33],
      ]),
      solid([
        [50, 27, 0.2],
        [55, 14],
        [67, 7],
        [80, 9, 0.3],
        [75, 20],
        [62, 27],
      ]),
    ],
    face: { x: 50, y: 71, gap: 9, k: 0.9, safe: [8, 6] },
  },
  bubble: {
    name: "Speech bubble",
    loops: () => [
      ellipse(51, 45, 36, 30, 16),
      solid([
        [30, 62],
        [42, 70],
        [33, 79],
        [22, 88, 0.3],
        [24, 76],
        [24, 66],
      ]),
    ],
    face: { x: 51, y: 45, gap: 10.5, k: 1, safe: [14, 10] },
  },
  octopus: {
    name: "Octopus",
    loops: () => [
      ellipse(50, 40, 28, 27, 16),
      tube([36, 56], [24, 70], [11, 66], 13, 7),
      tube([44, 60], [40, 78], [30, 86], 12, 7),
      tube([56, 60], [60, 78], [70, 86], 12, 7),
      tube([64, 56], [76, 70], [89, 66], 13, 7),
      roundRect(32, 46, 68, 66, 10),
    ],
    face: { x: 50, y: 42, gap: 10, k: 1, safe: [11, 8] },
  },
  cat: {
    name: "Cat",
    loops: () => [
      solid([
        [18, 62],
        [19, 46],
        [22, 30],
        [24, 15, 0.15],
        [40, 30],
        [50, 29],
        [60, 30],
        [76, 15, 0.15],
        [78, 30],
        [81, 46],
        [82, 62],
        [76, 79],
        [62, 86],
        [50, 87],
        [38, 86],
        [24, 79],
      ]),
    ],
    face: { x: 50, y: 56, gap: 11, k: 1, safe: [13, 9] },
  },
  bear: {
    name: "Bear",
    loops: () => [
      ellipse(50, 58, 32, 29, 16),
      ellipse(25, 31, 11.5, 11.5, 12),
      ellipse(75, 31, 11.5, 11.5, 12),
    ],
    face: { x: 50, y: 59, gap: 10.5, k: 1, safe: [13, 10] },
  },
  mushroom: {
    name: "Mushroom",
    loops: () => [
      solid([
        [11, 52, 0.6],
        [14, 36],
        [26, 21],
        [42, 14],
        [50, 13.5],
        [58, 14],
        [74, 21],
        [86, 36],
        [89, 52, 0.6],
        [76, 56],
        [50, 57.5],
        [24, 56],
      ]),
      solid([
        [33, 52],
        [67, 52],
        [68, 76],
        [65, 87, 0.6],
        [50, 89],
        [35, 87, 0.6],
        [32, 76],
      ]),
    ],
    face: { x: 50, y: 70, gap: 8.5, k: 0.86, safe: [7, 6] },
  },
  acorn: {
    name: "Acorn",
    loops: () => [
      solid([
        [17, 42, 0.5],
        [21, 29],
        [33, 20],
        [50, 17],
        [67, 20],
        [79, 29],
        [83, 42, 0.5],
        [70, 45],
        [50, 46],
        [30, 45],
      ]),
      tube([50, 20], [50, 13], [56, 8], 6.5, 5.5),
      solid([
        [24, 50, 0.5],
        [50, 51],
        [76, 50, 0.5],
        [76, 63],
        [69, 77],
        [58, 86],
        [50, 91, 0.3],
        [42, 86],
        [31, 77],
        [24, 63],
      ]),
    ],
    face: { x: 50, y: 64, gap: 9.5, k: 0.94, safe: [10, 6] },
  },
  star: {
    name: "Star",
    loops: () => {
      const p: Loop = [];
      for (let i = 0; i < 10; i++) {
        const a = -Math.PI / 2 + (i * Math.PI) / 5;
        const r = i % 2 ? 21 : 41;
        p.push([50 + r * Math.cos(a), 56 + r * Math.sin(a), i % 2 ? 0.9 : 0.35]);
      }
      return [solid(p)];
    },
    face: { x: 50, y: 56, gap: 8.5, k: 0.9, safe: [7, 6] },
  },
  drop: {
    name: "Drop",
    loops: () => [
      solid([
        [50, 9, 0.15],
        [61, 26],
        [73, 42],
        [79, 58],
        [76, 74],
        [65, 85],
        [50, 89],
        [35, 85],
        [24, 74],
        [21, 58],
        [27, 42],
        [39, 26],
      ]),
    ],
    face: { x: 50, y: 63, gap: 10, k: 1, safe: [11, 8] },
  },
  cactus: {
    name: "Cactus",
    loops: () => [
      roundRect(35, 14, 65, 89, 15, 4),
      tube([37, 62], [20, 64], [21, 38], 12, 12),
      tube([63, 54], [80, 56], [79, 32], 12, 12),
    ],
    face: { x: 50, y: 41, gap: 8, k: 0.88, safe: [6, 8] },
  },
  heart: {
    name: "Heart",
    loops: () => [
      solid([
        [50, 30, 0.3],
        [60, 19],
        [73, 15],
        [85, 22],
        [89, 36],
        [85, 52],
        [72, 68],
        [50, 88, 0.25],
        [28, 68],
        [15, 52],
        [11, 36],
        [15, 22],
        [27, 15],
        [40, 19],
      ]),
    ],
    face: { x: 50, y: 46, gap: 10.5, k: 1, safe: [12, 8] },
  },
  // From polvo-bot feat/crab-character (1ef049d9).
  crab: {
    name: "Crab",
    loops: () => {
      const left = [
        solid([
          [19, 15, 0.4], [12, 21], [8, 30], [8, 40], [13, 49], [23, 51], [31, 45],
          [35, 36], [34, 29], [30, 24, 0.4], [27, 35], [23, 37, 0.35], [19, 30], [18, 23],
        ]),
        tube([35, 59], [20, 59], [20, 46], 9, 8),
        tube([31, 59], [16, 54], [11, 68], 8, 5),
        tube([32, 66], [19, 62], [16, 78], 8, 5),
        tube([37, 70], [24, 71], [24, 86], 8, 5),
      ];
      const right = left.map((loop) => solid(
        loop.map(([x, y, tightness]): SilhouettePoint =>
          tightness === undefined ? [100 - x, y] : [100 - x, y, tightness],
        ),
      ));
      return [ellipse(50, 60, 28, 21, 16), ...left, ...right];
    },
    face: { x: 50, y: 57, gap: 9.5, k: 0.98, safe: [8, 6] },
  },
  brain: {
    name: "Brain",
    loops: () => [
      solid([
        [11, 34],
        [12, 28],
        [20, 21],
        [26, 22],
        [28, 16],
        [37, 12],
        [43, 15],
        [47, 10],
        [57, 10],
        [63, 14],
        [64, 18],
        [69, 16],
        [77, 20],
        [80, 26],
        [79, 29],
        [84, 28],
        [91, 35],
        [91, 42],
        [88, 45],
        [93, 45],
        [96, 53],
        [92, 61],
        [86, 64],
        [80, 64],
        [84, 68],
        [81, 76],
        [73, 80],
        [65, 78],
        [70, 87],
        [68, 91],
        [59, 91],
        [53, 79],
        [49, 72],
        [42, 72],
        [36, 69],
        [34, 63],
        [29, 66],
        [16, 66],
        [7, 61],
        [4, 52],
        [6, 47],
        [4, 43],
        [7, 36],
        [13, 34],
      ]),
    ],
    face: { x: 41.5, y: 45, gap: 9, k: 1, safe: [6, 4] },
  },
};

export function isSilhouetteShape(id: unknown): id is SilhouetteShapeId {
  return typeof id === "string" && (SILHOUETTE_SHAPES as readonly string[]).includes(id);
}

