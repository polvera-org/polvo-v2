import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { LimitWindow } from '../../api'
import { gaugesOf } from './limitGauges'
import { clock } from './words'

beforeEach(() => vi.stubEnv('TZ', 'UTC'))
afterEach(() => vi.unstubAllEnvs())

const NOW = Date.parse('2026-12-22T23:00:00Z')
const limit = (period: LimitWindow['period'], used_percent: number, resets_at?: string, more = {}): LimitWindow => ({
  period,
  used_percent,
  resets_at,
  read_at: new Date(NOW).toISOString(),
  ...more,
})
const gauge = (window: LimitWindow, now = NOW) => gaugesOf([window], now)[0]
/** The line that says how far the time is. */
const timeLine = (period: LimitWindow['period'], reset: string, now: string) =>
  gauge(limit(period, 1, reset, { read_at: now }), Date.parse(now)).lines[0]

it('says how far the time of a limit is', () => {
  const week = gauge(limit('week', 29, '2026-12-27T12:00:00Z'))
  expect(week).toMatchObject({ value: '29%', state: 'used', lines: ['Now: day 3 of 7', 'Resets Sun 27 Dec'] })
  expect(week.passed).toBeCloseTo((100 * 59) / 168)
  // Within a day, the hour says more than the date.
  const reset = '2026-12-22T23:42:00Z'
  const hours = gauge(limit('five_hours', 82, reset))
  expect(hours.lines).toEqual(['Now: hour 5 of 5', `Resets ${clock(new Date(reset))}`])
  // The first and the last moment, and a clock that is behind the one of the provider.
  const at = (time: string) => timeLine('week', '2026-12-27T12:00:00Z', time)
  expect(at('2026-12-20T12:00:00Z')).toBe('Now: day 1 of 7')
  expect(at('2026-12-27T11:59:59Z')).toBe('Now: day 7 of 7')
  expect(at('2026-12-20T11:00:00Z')).toBe('Now: day 1 of 7')
})

it('names the day of the reset where the browser is, and counts the same days everywhere', () => {
  const lines = ['America/Los_Angeles', 'Pacific/Auckland'].map((zone) => {
    vi.stubEnv('TZ', zone)
    return gauge(limit('week', 29, '2026-12-28T00:00:00Z')).lines
  })
  expect(lines).toEqual([
    ['Now: day 2 of 7', 'Resets Sun 27 Dec'],
    ['Now: day 2 of 7', 'Resets Mon 28 Dec'],
  ])
})

it('gives a month the length it has', () => {
  const day = (reset: string, now: string) => timeLine('month', reset, now)
  expect(day('2027-01-17T12:00:00Z', '2026-12-22T23:00:00Z')).toBe('Now: day 6 of 31')
  expect(day('2027-03-17T12:00:00Z', '2027-03-01T12:00:00Z')).toBe('Now: day 13 of 28')
  // There is no 31 February.
  expect(day('2027-03-31T12:00:00Z', '2027-03-01T12:00:00Z')).toBe('Now: day 2 of 31')
})

it('is ahead from ten points on, and reached only at 100%', () => {
  const half = '2026-12-26T11:00:00Z'
  const states = [59.9, 60, 99.7, 100].map((used) => {
    const { state, value, lines } = gauge(limit('week', used, half))
    return [state, value, lines[0]]
  })
  expect(states).toEqual([
    ['used', '60%', 'Now: day 4 of 7'],
    ['ahead', '60%', 'Ahead of even use'],
    ['ahead', '99%', 'Ahead of even use'],
    ['reached', '100%', 'Limit reached'],
  ])
})

it('does not let a little use read as none', () => {
  expect(gauge(limit('week', 0.4, '2026-12-27T12:00:00Z'))).toMatchObject({ value: '<1%', state: 'used' })
  const untouched = gauge(limit('week', 0, '2026-12-27T12:00:00Z'))
  expect(untouched).toMatchObject({ value: '0%', state: 'untouched', lines: [], sentence: 'Week: 0% used.' })
  expect(untouched.passed).toBeUndefined()
})

it('leaves out what has reset since the reading', () => {
  const limits = [limit('five_hours', 80, '2026-12-22T22:59:59Z'), limit('week', 29, '2026-12-27T12:00:00Z')]
  expect(gaugesOf(limits, NOW).map(({ name }) => name)).toEqual(['Week'])
  expect(gaugesOf(limits, Date.parse('2026-12-28T00:00:00Z'))).toEqual([])
})

it('groups the limits when each is for some models, and names the one that is', () => {
  const names = (...models: (string | undefined)[]) =>
    gaugesOf(models.map((models) => limit('week', 0, undefined, { models })), NOW).map(({ group, name }) => [group, name])
  expect(names('Gemini', 'Claude and GPT')).toEqual([
    ['Gemini', 'Week'],
    ['Claude and GPT', 'Week'],
  ])
  expect(names(undefined, 'Fable')).toEqual([
    [undefined, 'Week'],
    [undefined, 'Fable week'],
  ])
})

it('says all of it in words, and when it was read if that was over a day ago', () => {
  const reset = '2026-12-27T12:00:00Z'
  const old = limit('week', 29, reset, { read_at: '2026-12-21T12:00:00Z' })
  expect(gauge(old)).toMatchObject({
    lines: ['Now: day 3 of 7', 'Resets Sun 27 Dec', 'Read Mon 21 Dec'],
    sentence: `Week: 29% used. Now day 3 of 7, near or below even use. Resets Sunday 27 December, ${clock(new Date(reset))}. Read Monday 21 December.`,
  })
  const gemini = limit('five_hours', 0.4, undefined, { models: 'Gemini' })
  expect(gauge(gemini).sentence).toBe('Gemini, 5 hours: under 1% used.')
})
