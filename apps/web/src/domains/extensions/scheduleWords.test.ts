import { expect, it } from 'vitest'
import type { Day } from '../../api'
import {
  changedIn,
  daysText,
  formOf,
  nextTime,
  readTime,
  sameTime,
  timeHint,
  timeText,
  typedTime,
  zoneChoices,
  zoneText,
} from './scheduleWords'

const days = (text: string) => text.split(' ') as Day[]

it('says the days in as few words as they need', () => {
  expect(daysText(days('mon tue wed thu fri sat sun'))).toBe('Every day')
  expect(daysText(days('mon tue wed thu fri'))).toBe('Monday to Friday')
  expect(daysText(days('sat sun'))).toBe('Saturday and Sunday')
  expect(daysText(days('mon wed fri'))).toBe('Monday, Wednesday, and Friday')
  expect(daysText(days('thu'))).toBe('Thursday')
})

it.each([
  // On the half hour and off it.
  ['8', '08:00'],
  ['8:15', '08:15'],
  ['815', '08:15'],
  ['0815', '08:15'],
  ['800', '08:00'],
  ['0800', '08:00'],
  ['8.00', '08:00'],
  ['8 15', '08:15'],
  ['2007', '20:07'],
  ['20.05', '20:05'],
  ['20h15', '20:15'],
  ['8h', '08:00'],
  ['23:59', '23:59'],
  ['0:00', '00:00'],
  ['0', '00:00'],
  // Am and pm.
  ['8am', '08:00'],
  ['8pm', '20:00'],
  ['8 PM', '20:00'],
  ['8p', '20:00'],
  ['8 a.m.', '08:00'],
  ['8:07 p. m.', '20:07'],
  ['800pm', '20:00'],
  ['08:00\u202fPM', '20:00'],
  // Twelve is noon unless it says am.
  ['12', '12:00'],
  ['12:30', '12:30'],
  ['12pm', '12:00'],
  ['12:30 p.m.', '12:30'],
  ['12am', '00:00'],
  ['12:01 am', '00:01'],
  ['noon', '12:00'],
  ['Midnight', '00:00'],
  ['８：１５', '08:15'],
  // Marks that nobody sees, from a copied text.
  ['8pm\u200e', '20:00'],
  ['\ufeff8:\u200b15', '08:15'],
])('reads the time %s as %s', (text, time) => expect(readTime(text)).toBe(time))

it.each(['', ' ', '24', '24:00', '8:60', '13 pm', '0 am', '8:1', '-8', '8:', '8:155', '12345', 'morning', 'am', 'constructor'])(
  'does not take "%s" for a time',
  (text) => expect(readTime(text)).toBeUndefined(),
)

it('reads back every minute that it puts in the field', () => {
  for (let minute = 0; minute < 1440; minute++) {
    const at = `${String(Math.floor(minute / 60)).padStart(2, '0')}:${String(minute % 60).padStart(2, '0')}`
    expect(readTime(typedTime(at))).toBe(at)
  }
})

it('keeps what was changed in a form, and takes the rest from what is saved', () => {
  const before = { days: days('mon'), at: '09:00', zone: 'Asia/Calcutta' }
  const after = { days: days('sat sun'), at: '17:00', zone: 'Europe/Lisbon' }
  expect(changedIn(formOf(before, {}), before)).toEqual({})
  expect(changedIn({ ...formOf(before, {}), zone: 'Asia/Kolkata' }, before)).toEqual({})
  expect(formOf(after, {})).toEqual({ ...after, at: typedTime('17:00') })
  const changed = changedIn({ ...formOf(before, {}), at: '8p' }, before)
  expect(changed).toEqual({ at: '8p' })
  expect(formOf(after, changed)).toEqual({ ...after, at: '8p' })
})

it('says how it reads what was typed', () => {
  expect(timeHint('12')).toBe(`Read as ${timeText('12:00')}, noon.`)
  expect(timeHint('12am')).toBe(`Read as ${timeText('00:00')}, midnight.`)
  expect(timeHint('8pm')).toBe(`Read as ${timeText('20:00')}.`)
  expect(timeHint('\u200e')).toMatch(/^Type a time/)
  expect(timeHint('8:6x\u200e')).toContain('“8:6x” is not a time.')
  expect(timeHint('8:6x')).toContain('“8:6x” is not a time.')
  expect(timeHint(typedTime('08:00'))).toMatch(/^Any time/)
})

it('says the next time on the clocks of the owner, and on the ones of the schedule when they differ', () => {
  const now = Date.parse('2026-12-24T22:00:00Z')
  const next = (at: string, zone: string, mine: string) => nextTime(Date.parse(at), now, zone, mine)
  const eight = timeText('08:00')
  // Other names, same clocks.
  expect(next('2026-12-25T08:00:00Z', 'Europe/London', 'Europe/Lisbon')).toEqual({
    yours: `tomorrow at ${eight}`,
    theirs: undefined,
  })
  // It is the 25th in Auckland already, so the 25th there is today.
  expect(next('2026-12-24T23:30:00Z', 'Pacific/Auckland', 'Pacific/Auckland').yours).toMatch(/^today at /)
  expect(next('2026-12-25T16:00:00Z', 'America/Los_Angeles', 'Pacific/Auckland')).toEqual({
    yours: `tomorrow at ${timeText('05:00')}`,
    theirs: `Fri 25 Dec at ${eight}`,
  })
  expect(next('2026-12-28T08:00:00Z', 'Europe/Lisbon', 'Europe/Lisbon').yours).toBe(`Mon 28 Dec at ${eight}`)
  // A zone that this browser does not know has no clocks to show.
  expect(next('2026-12-25T08:00:00Z', 'Europe/Atlantis', 'Europe/Lisbon').theirs).toBeUndefined()
})

it('knows tomorrow over a night in which the clocks change', () => {
  // Sunday 28 March 2027 has 23 hours in Berlin. 24 hours after Saturday 23:30 it is Monday.
  const now = Date.parse('2027-03-27T22:30:00Z')
  const next = nextTime(Date.parse('2027-03-28T06:00:00Z'), now, 'Europe/Berlin', 'Europe/Berlin')
  expect(next.yours).toBe(`tomorrow at ${timeText('08:00')}`)
})

it('offers a zone that is saved also when the browser does not list it', () => {
  const names = zoneChoices('Europe/Atlantis').map(({ value }) => value)
  expect(names).toContain('Europe/Atlantis')
  expect(names).toContain('UTC')
})

it('shows a renamed city once, by its name of today, and finds it by both', () => {
  const found = (text: string) => zoneChoices('Asia/Calcutta').filter(({ keywords }) => keywords.includes(text))
  const kolkata = { value: 'Asia/Kolkata', label: 'Asia/Kolkata', keywords: 'Asia/Kolkata Asia/Calcutta' }
  expect(found('Kolkata')).toEqual([kolkata])
  expect(found('Calcutta')).toEqual([kolkata])
  for (const city of ['Kyiv', 'Kathmandu', 'Ho_Chi_Minh', 'Yangon', 'Nuuk']) expect(found(city), city).toHaveLength(1)
  expect(zoneText('Europe/Kiev')).toBe('Europe/Kyiv')
  // The other name is no change.
  const time = { days: days('mon'), at: '08:00' }
  expect(sameTime({ ...time, zone: 'Europe/Kiev' }, { ...time, zone: 'Europe/Kyiv' })).toBe(true)
})
