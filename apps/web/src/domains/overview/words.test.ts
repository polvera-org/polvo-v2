import { expect, it } from 'vitest'
import { at, NOW } from './testActivity'
import { dayName, duration, monthName, shortDuration, when } from './words'

it('writes how long', () => {
  const minutes = [0.5, 1, 41, 59.7, 60, 70, 605].map((n) => n * 60_000)
  expect(minutes.map(duration)).toEqual(['under 1 min', '1 min', '41 min', '1 h', '1 h', '1 h 10 min', '10 h 05 min'])
  expect(shortDuration(70 * 60_000)).toBe('1 h 10')
})

it('writes when', () => {
  expect(when(Date.parse(at(15, 23)), NOW)).toMatch(/^Yesterday /)
  expect(when(Date.parse(at(9)), NOW)).toBe('Wed 9 Dec')
  expect(dayName(Date.parse(at(10)), NOW)).toBe('Thursday')
  expect(dayName(Date.parse(at(9)), NOW)).toBe('9 December')
})

it('names the month of the server, also when the browser is behind it', () => {
  expect(monthName('2026-12-01T00:00:00.000Z')).toBe('December')
  expect(monthName('2026-11-30T11:00:00.000Z')).toBe('December')
})
