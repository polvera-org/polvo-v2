import type { CSSProperties } from 'react'

/**
 * A soft shape where something is still to come. `at` says how far across the page it stands, from 0 to 1:
 * the tide reaches it then, so that one wave passes through all of them. Bones stand in a `.bones` box with
 * `aria-hidden`, which shows them only after a blink.
 */
export function Bone({
  width,
  height,
  at = 0,
}: {
  width: string | number
  /** Without it, as high as the letters of its line. */
  height?: number
  at?: number
}) {
  return <i className="bone" style={{ width, height, '--at': at } as CSSProperties} />
}
