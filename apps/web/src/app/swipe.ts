/** What the movement of a finger means for the two drawers of a phone. */
export type Side = 'left' | 'right'

/** Less than this, in px, is not a direction yet. Browsers start to scroll after about 10. */
const SLOP = 8
/** A swipe for Files starts this close to the right edge of the screen, in px. */
const EDGE = 40
/** A swipe goes this many times further sideways than up or down. */
const FLAT = 1.5
/** A finger that lifts faster than this, in px per ms, decides by its direction, however short its way. */
const FLICK = 0.3
/** The last part of the movement, in ms, that says how fast the finger lifts. */
const RECENT = 100

export type Move = {
  dx: number
  dy: number
  startX: number
  /** Of the screen. */
  width: number
  open: Side | null
  /** Whether this page has a Files drawer. */
  files: boolean
}

/** The drawer that a finger moves, null for none, or 'wait' while it is too early to say. */
export function swipedSide({ dx, dy, startX, width, open, files }: Move): Side | null | 'wait' {
  if (Math.max(Math.abs(dx), Math.abs(dy)) < SLOP) return 'wait'
  if (Math.abs(dx) < FLAT * Math.abs(dy)) return null
  // An open drawer only goes back the way it came.
  if (open) return dx < 0 === (open === 'left') ? open : null
  if (dx > 0) return 'left'
  return files && startX >= width - EDGE ? 'right' : null
}

/** Px per ms at the end of the movement, positive to the right. A finger that rested first has no speed. */
export function liftSpeed(points: { x: number; time: number }[], now: number): number {
  const recent = points.filter(({ time }) => now - time <= RECENT)
  if (recent.length < 2) return 0
  return (recent.at(-1)!.x - recent[0].x) / Math.max(1, now - recent[0].time)
}

/** Whether a drawer ends open. `shown` goes from 0 to 1, and `speed` is positive on the way to open. */
export const endsOpen = (shown: number, speed: number) => (Math.abs(speed) > FLICK ? speed > 0 : shown > 0.5)
