/*
 * The `silhouette` style behind the `CharacterStyle` contract: a still picture for lists, and a
 * live character that blinks, bobs, looks around, thinks, talks and feels.
 */
import type { AvatarOptions, AvatarSource, CharacterStyle, Look } from "../contract.js";
import { silhouetteParts, silhouetteSvgMarkup, type SilhouetteMotion } from "./frame.js";
import {
  SILHOUETTE_STYLE_ID,
  silhouetteLookOf,
  silhouetteSpecForSeed,
  silhouetteSpecOfLook,
  type SilhouetteSpec,
} from "./look.js";
import {
  createSilhouetteMover,
  SILHOUETTE_DEPTH_FROM,
  SILHOUETTE_IDLE_FPS,
  type SilhouetteInput,
} from "./silhouette-mover.js";
import { mountSilhouette } from "./silhouette-mount.js";

export { SILHOUETTE_DEPTH_FROM, SILHOUETTE_IDLE_FPS, createSilhouetteMover } from "./silhouette-mover.js";

export function silhouetteStill(
  spec: SilhouetteSpec,
  px: number,
  { state = "idle", emotion = null }: AvatarOptions = {},
): SilhouetteMotion | undefined {
  if (state === "idle" && !emotion) return undefined;
  const mover = createSilhouetteMover(spec, px);
  const input: SilhouetteInput = {
    state,
    emotion: emotion ?? null,
    emotionAge: 9,
    level: state === "talking" ? 0.45 : 0,
    pointer: null,
    depth: false,
    still: true,
  };
  let motion = mover.step(0.5, input);
  for (let i = 0; i < 5; i++) motion = mover.step(0.5, input);
  if (state === "talking" && !emotion) motion = { ...motion, mouth: 0.45 };
  return motion;
}

export const silhouetteStyle: CharacterStyle = {
  id: SILHOUETTE_STYLE_ID,
  name: "Silhouette",
  defaultLook(seed: string): Look {
    return silhouetteLookOf(silhouetteSpecForSeed(seed));
  },
  avatar(look: Look, size: number, options: AvatarOptions = {}): AvatarSource {
    const px = Number.isFinite(size) && size > 0 ? size : 96;
    const spec = silhouetteSpecOfLook(look);
    return {
      kind: "svg",
      markup: silhouetteSvgMarkup(spec, px, silhouetteStill(spec, px, options), { size: px }),
      width: px,
      height: px,
    };
  },
  mount: mountSilhouette,
};