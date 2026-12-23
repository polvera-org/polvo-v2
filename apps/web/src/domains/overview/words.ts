const MINUTE = 60_000

export const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`

export const capital = (text: string) => text[0].toUpperCase() + text.slice(1)

/** `41 min`, or `1 h 10 min`. */
export function duration(ms: number) {
  if (ms < MINUTE) return 'under 1 min'
  return hours(ms, ' min')
}

/** The same for a narrow place: `1 h 10`. */
export function shortDuration(ms: number) {
  return ms < MINUTE ? '<1 min' : hours(ms, '')
}

function hours(ms: number, unit: string) {
  const minutes = Math.round(ms / MINUTE)
  if (minutes < 60) return `${minutes} min`
  const rest = minutes % 60
  return `${Math.floor(minutes / 60)} h${rest ? ` ${String(rest).padStart(2, '0')}${unit}` : ''}`
}

const name = (date: Date, options: Intl.DateTimeFormatOptions) => date.toLocaleDateString('en-US', options)
export const month = (date: Date) => name(date, { month: 'long' })
export const weekday = (date: Date) => name(date, { weekday: 'long' })
/** `14 December` */
export const dayAndMonth = (date: Date) => `${date.getDate()} ${name(date, { month: 'long' })}`

/** The first moment of a day, `days` after the one of `date`. */
export const dayStart = (date: Date | number, days = 0) => {
  const day = new Date(date)
  return new Date(day.getFullYear(), day.getMonth(), day.getDate() + days)
}

export const clock = (at: Date) => at.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })

/** `02:14` today, `Yesterday 23:40`, and `Wed 16 Dec` before that. */
export function when(at: number, now: number) {
  const date = new Date(at)
  if (at >= dayStart(now).getTime()) return clock(date)
  if (at >= dayStart(now, -1).getTime()) return `Yesterday ${clock(date)}`
  return shortDate(date)
}

/** `Sun 27 Dec` */
export const shortDate = (date: Date) =>
  `${name(date, { weekday: 'short' })} ${date.getDate()} ${name(date, { month: 'short' })}`

/** `Wednesday` in the last week, and `16 December` before that. */
export function dayName(at: number, now: number) {
  const date = new Date(at)
  return at >= dayStart(now, -6).getTime() ? weekday(date) : dayAndMonth(date)
}

/** The month that began at `start` on the server, also where the browser's clock is still in the month before. */
export function monthName(start: string) {
  const middle = new Date(start)
  middle.setDate(middle.getDate() + 14)
  return month(middle)
}

export function usd(amount: number) {
  return amount.toLocaleString(undefined, { style: 'currency', currency: 'USD' })
}

/** Without the cents when there are none. */
export function fee(amount: number) {
  const digits = Number.isInteger(amount) ? 0 : 2
  return amount.toLocaleString(undefined, { style: 'currency', currency: 'USD', minimumFractionDigits: digits })
}
