import type { SilhouetteInput, SilhouetteMover } from "./silhouette-mover-impl.js";
import type { SilhouetteNodes } from "./frame.js";
import type { SilhouetteSpec } from "./look.js";

export type SilhouetteMountAnimatorArgs = {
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
};