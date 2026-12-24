import { expect, it } from 'vitest'
import type { Day } from '../../api'
import { daysText, nextTime, readTime, timeText, zones } from './scheduleWords'

const days = (text: string) => text.split(' ') as Day[]

it('says the days in as few words as they need', () => {
  expect(daysText(days('mon tue wed thu fri sat sun'))).toBe('Every day')
  expect(daysText(days('mon tue wed thu fri'))).toBe('Monday to Friday')
  expect(daysText(days('sat sun'))).toBe('Saturday and Sunday')
  expect(daysText(days('mon wed fri'))).toBe('Monday, Wednesday, and Friday')
  expect(daysText(days('thu'))).toBe('Thursday')
})

it('reads a time as people type it', () => {
  const read = { '8': '08:00', '8:15': '08:15', '815': '08:15', '0815': '08:15', '20.05': '20:05', '8 pm': '20:00' }
  for (const [text, time] of Object.entries(read)) expect(readTime(text), text).toBe(time)
  expect(readTime('12am')).toBe('00:00')
  expect(readTime('12:30 p.m.')).toBe('12:30')
  for (const text of ['', '24', '8:60', '13 pm', 'noon', '8:1', '-8']) expect(readTime(text), text).toBeUndefined()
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
  expect(zones('Europe/Atlantis')).toContain('Europe/Atlantis')
  expect(zones()).toContain('UTC')
})
