import { DAYS, type Day, type ScheduleTime } from '../../api'

const list = new Intl.ListFormat('en', { type: 'conjunction' })

export const dayName = (day: Day) =>
  // 1 January 2024 was a Monday.
  new Date(Date.UTC(2024, 0, 1 + DAYS.indexOf(day))).toLocaleDateString('en-US', { weekday: 'long', timeZone: 'UTC' })

/** `Every day`, `Monday to Friday`, or the days one by one. */
export function daysText(days: Day[]) {
  if (days.length === DAYS.length) return 'Every day'
  const first = DAYS.indexOf(days[0])
  const inARow = days.every((day, at) => DAYS.indexOf(day) === first + at)
  if (inARow && days.length > 2) return `${dayName(days[0])} to ${dayName(days[days.length - 1])}`
  return list.format(days.map(dayName))
}

const CLOCK = { hour: '2-digit', minute: '2-digit' } as const

/** `08:00` as the browser of the owner writes a time. */
export const timeText = (at: string) =>
  new Date(`2024-01-01T${at}:00Z`).toLocaleTimeString([], { ...CLOCK, timeZone: 'UTC' })

export const timeOfSchedule = ({ days, at }: ScheduleTime) => `${daysText(days)} at ${timeText(at)}`

/** A time that was typed, such as `8:15`, `815` or `8 pm`, as `HH:MM`. */
export function readTime(text: string): string | undefined {
  const typed = /^(\d{1,2})(?:[:. ]?(\d{2}))?\s*(?:([ap])\.?m?\.?)?$/i.exec(text.trim())
  if (!typed) return undefined
  const half = typed[3]?.toLowerCase()
  const minute = Number(typed[2] ?? 0)
  let hour = Number(typed[1])
  if (half) {
    if (hour < 1 || hour > 12) return undefined
    hour = (hour % 12) + (half === 'p' ? 12 : 0)
  }
  if (hour > 23 || minute > 59) return undefined
  return `${String(hour).padStart(2, '0')}:${String(minute).padStart(2, '0')}`
}

export const sameTime = (a: ScheduleTime, b: ScheduleTime) =>
  a.at === b.at && a.zone === b.zone && a.days.join() === b.days.join()

export const browserZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone ?? 'UTC'

export const zoneText = (zone: string) => zone.replaceAll('_', ' ')

/** The zones that the browser knows, and the ones in `also`: the name that is saved can be one that it does not list. */
export const zones = (...also: string[]) => [...new Set([...Intl.supportedValuesOf('timeZone'), 'UTC', ...also])].sort()

/** The day of a moment in a zone, as `2026-12-25`. */
const dayIn = (at: number, timeZone: string) => new Date(at).toLocaleDateString('en-CA', { timeZone })

/** `Fri 25 Dec at 08:00` on the clocks of a zone. */
function momentIn(at: number, timeZone: string) {
  const date = new Date(at)
  const part = (options: Intl.DateTimeFormatOptions) => date.toLocaleDateString('en-US', { timeZone, ...options })
  const day = `${part({ weekday: 'short' })} ${part({ day: 'numeric' })} ${part({ month: 'short' })}`
  return { day, clock: date.toLocaleTimeString([], { ...CLOCK, timeZone }) }
}

/**
 * When a schedule comes next, on the owner's clocks, and on its own when those show something else. Only the
 * owner's say `today` and `tomorrow`: those are other days elsewhere.
 */
export function nextTime(at: number, now: number, zone: string, mine = browserZone()) {
  const here = momentIn(at, mine)
  const today = dayIn(now, mine)
  const tomorrow = new Date(Date.parse(today) + 86_400_000).toISOString().slice(0, 10)
  const day = { [today]: 'today', [tomorrow]: 'tomorrow' }[dayIn(at, mine)] ?? here.day
  const yours = `${day} at ${here.clock}`
  let there
  try {
    there = momentIn(at, zone)
  } catch {
    // The computer that runs Polvo can know a zone that this browser does not.
  }
  const same = !there || (there.day === here.day && there.clock === here.clock)
  return { yours, theirs: same ? undefined : `${there!.day} at ${there!.clock}` }
}
