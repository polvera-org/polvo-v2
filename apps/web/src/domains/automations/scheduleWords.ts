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

/** What was typed, without the marks that nobody sees and that a copied text can hold. */
const visible = (text: string) => text.replace(/\p{Default_Ignorable_Code_Point}/gu, '').trim()

const WORDS: Record<string, string> = { noon: '12:00', midnight: '00:00' }

/**
 * A time that was typed, such as `8:15`, `815`, `8 pm`, `20h15` or `noon`, as `HH:MM`. Without am or pm it is
 * on the 24-hour clock, so `12` is noon and `8` is in the morning.
 */
export function readTime(text: string): string | undefined {
  // A Japanese keyboard types wide digits.
  const plain = visible(text.normalize('NFKC')).toLowerCase()
  if (Object.hasOwn(WORDS, plain)) return WORDS[plain]
  const typed = /^(\d{1,2})(?:\s*[:.h]?\s*(\d{2}))?\s*(?:h|([ap])\.?\s?(?:m\.?)?)?$/.exec(plain)
  if (!typed) return undefined
  const half = typed[3]
  const minute = Number(typed[2] ?? 0)
  let hour = Number(typed[1])
  if (half) {
    if (hour < 1 || hour > 12) return undefined
    hour = (hour % 12) + (half === 'p' ? 12 : 0)
  }
  if (hour > 23 || minute > 59) return undefined
  return `${String(hour).padStart(2, '0')}:${String(minute).padStart(2, '0')}`
}

/** `HH:MM` as it stands in the field: as the browser writes it, unless `readTime` cannot read that back. */
export function typedTime(at: string) {
  const text = timeText(at)
  return readTime(text) === at ? text : at
}

/** What the field says under what was typed: how Polvo reads it, before anything is saved. */
export function timeHint(text: string) {
  const at = readTime(text)
  if (!visible(text)) return 'Type a time, such as 8:15 or 8\u00a0pm.'
  if (!at) return `“${visible(text)}” is not a time. Type one such as 8:15 or 8\u00a0pm.`
  if (text === typedTime(at)) return 'Any time, such as 8:15 or 8\u00a0pm.'
  const word = Object.keys(WORDS).find((name) => WORDS[name] === at)
  return `Read as ${timeText(at)}${word ? `, ${word}` : ''}.`
}

/** The names that a city had before, which some browsers still give. Polvo takes both. */
const RENAMED: Record<string, string> = {
  'Africa/Asmera': 'Africa/Asmara',
  'America/Coral_Harbour': 'America/Atikokan',
  'America/Godthab': 'America/Nuuk',
  'Asia/Calcutta': 'Asia/Kolkata',
  'Asia/Katmandu': 'Asia/Kathmandu',
  'Asia/Rangoon': 'Asia/Yangon',
  'Asia/Saigon': 'Asia/Ho_Chi_Minh',
  'Atlantic/Faeroe': 'Atlantic/Faroe',
  'Europe/Kiev': 'Europe/Kyiv',
  'Pacific/Enderbury': 'Pacific/Kanton',
  'Pacific/Ponape': 'Pacific/Pohnpei',
  'Pacific/Truk': 'Pacific/Chuuk',
}

/** The name that a zone has today. */
export const currentZone = (zone: string) => RENAMED[zone] ?? zone

export const sameTime = (a: ScheduleTime, b: ScheduleTime) =>
  a.at === b.at && currentZone(a.zone) === currentZone(b.zone) && a.days.join() === b.days.join()

/** The form of a schedule: what is saved, with what the owner changed. `at` is text, as it stands in the field. */
export const formOf = (saved: ScheduleTime, changed: Partial<ScheduleTime>): ScheduleTime => ({
  days: saved.days,
  at: typedTime(saved.at),
  zone: saved.zone,
  ...changed,
})

/** What differs in the form from what is saved. The rest of the form follows what other windows save. */
export function changedIn(form: ScheduleTime, saved: ScheduleTime): Partial<ScheduleTime> {
  return {
    ...(form.days.join() !== saved.days.join() && { days: form.days }),
    ...(form.at !== typedTime(saved.at) && { at: form.at }),
    ...(currentZone(form.zone) !== currentZone(saved.zone) && { zone: form.zone }),
  }
}

export const browserZone = () => currentZone(Intl.DateTimeFormat().resolvedOptions().timeZone ?? 'UTC')

export const zoneText = (zone: string) => currentZone(zone).replaceAll('_', ' ')

/**
 * The zones to choose from: the ones that the browser knows, and the ones in `also`, because the name that is
 * saved can be one that it does not list. The search finds a renamed one by both names.
 */
export function zoneChoices(...also: string[]) {
  const names = new Set([...Intl.supportedValuesOf('timeZone'), 'UTC', ...also].map(currentZone))
  const before = Object.fromEntries(Object.entries(RENAMED).map(([old, name]) => [name, old]))
  return [...names].sort().map((value) => ({
    value,
    label: zoneText(value),
    keywords: before[value] ? `${value} ${before[value]}` : value,
  }))
}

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
