import type { LimitWindow } from '../../api'
import { capital, clock, dayAndMonth, shortDate, weekday } from './words'

const HOUR = 3_600_000
const DAY = 24 * HOUR

export type LimitGauge = {
  key: string
  /** The models it is for, when every limit of the account names some. */
  group?: string
  name: string
  used: number
  value: string
  /** `ahead` is well ahead of even use. */
  state: 'untouched' | 'used' | 'ahead' | 'reached'
  /** The share of the time that has passed, which even use would have used. Missing if it is not known. */
  passed?: number
  lines: string[]
  /** All of it in words. */
  sentence: string
}

/** A month starts on the day of its reset, or on the last day of a month without that day. */
function monthBefore(reset: Date) {
  const start = new Date(reset)
  start.setUTCDate(1)
  start.setUTCMonth(start.getUTCMonth() - 1)
  const days = new Date(Date.UTC(start.getUTCFullYear(), start.getUTCMonth() + 1, 0)).getUTCDate()
  start.setUTCDate(Math.min(reset.getUTCDate(), days))
  return start
}

/** How much of the time before a reset has passed, in percent and in words such as `day 3 of 7`. */
function progress(period: LimitWindow['period'], reset: Date, now: number) {
  const length = { five_hours: () => 5 * HOUR, week: () => 7 * DAY, month: () => +reset - +monthBefore(reset) }[period]()
  const gone = Math.min(Math.max(length - (+reset - now), 0), length)
  const [unit, word] = period === 'five_hours' ? [HOUR, 'hour'] : [DAY, 'day']
  const units = Math.round(length / unit)
  return { passed: (100 * gone) / length, at: `${word} ${Math.min(Math.floor(gone / unit) + 1, units)} of ${units}` }
}

/** A little use does not read as none, nor almost all as all. */
const percent = (used: number) => (used > 0 && used < 1 ? '<1%' : `${used < 100 ? Math.min(Math.round(used), 99) : 100}%`)

/** The limits to draw. One that has reset since the reading is left out: nobody knows its use now. */
export function gaugesOf(limits: LimitWindow[], now: number): LimitGauge[] {
  const shown = limits.filter(({ resets_at }) => !resets_at || Date.parse(resets_at) > now)
  const grouped = shown.every(({ models }) => models)
  return shown.map(({ models, period, used_percent: used, resets_at, read_at }) => {
    const length = { five_hours: '5 hours', week: 'week', month: 'month' }[period]
    const name = capital(models && !grouped ? `${models} ${length}` : length)
    const value = percent(used)
    const reset = used > 0 && resets_at ? new Date(resets_at) : undefined
    const time = reset && progress(period, reset, now)
    const state = used >= 100 ? 'reached' : !used ? 'untouched' : time && used - time.passed >= 10 ? 'ahead' : 'used'

    const lines: string[] = []
    const words = [`${grouped ? `${models}, ${length}` : name}: ${value === '<1%' ? 'under 1%' : value} used.`]
    if (state === 'reached') {
      lines.push('Limit reached')
      words.push(time ? `Limit reached. Now ${time.at}.` : 'Limit reached.')
    } else if (time) {
      if (state === 'ahead') lines.push('Ahead of even use')
      lines.push(`Now: ${time.at}`)
      words.push(`Now ${time.at}, ${state === 'ahead' ? 'ahead of' : 'near or below'} even use.`)
    }
    if (reset) {
      const soon = +reset - now < DAY
      lines.push(`Resets ${soon ? clock(reset) : shortDate(reset)}`)
      words.push(`Resets ${soon ? '' : `${weekday(reset)} ${dayAndMonth(reset)}, `}${clock(reset)}.`)
    }
    const read = new Date(read_at)
    if (now - +read > DAY) {
      lines.push(`Read ${shortDate(read)}`)
      words.push(`Read ${weekday(read)} ${dayAndMonth(read)}.`)
    }
    return {
      key: `${models}/${period}`,
      group: grouped ? models : undefined,
      name,
      used,
      value,
      state,
      passed: time?.passed,
      lines,
      sentence: words.join(' '),
    }
  })
}
