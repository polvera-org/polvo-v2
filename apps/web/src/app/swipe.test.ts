import { expect, it } from 'vitest'
import { endsOpen, liftSpeed, swipedSide, type Move } from './swipe'

const side = (move: Partial<Move>) =>
  swipedSide({ dx: 0, dy: 0, startX: 200, width: 390, open: null, files: true, ...move })

it('waits for a direction', () => {
  expect(side({ dx: 7, dy: 7 })).toBe('wait')
  expect(side({ dx: -7, startX: 385 })).toBe('wait')
})

it('opens the menu from anywhere and Files from the right edge only', () => {
  expect(side({ dx: 9, startX: 5 })).toBe('left')
  expect(side({ dx: 9, startX: 385 })).toBe('left')
  expect(side({ dx: -9, startX: 350 })).toBe('right')
  expect(side({ dx: -9, startX: 349 })).toBeNull()
  expect(side({ dx: -9, startX: 385, files: false })).toBeNull()
})

it('leaves up, down and diagonal alone', () => {
  expect(side({ dy: 12 })).toBeNull()
  expect(side({ dx: 10, dy: 10 })).toBeNull()
  expect(side({ dx: -10, dy: -10, startX: 385 })).toBeNull()
  expect(side({ dx: 15, dy: 9 })).toBe('left')
})

it('closes an open drawer the way it came, and opens no other', () => {
  expect(side({ dx: -9, open: 'left' })).toBe('left')
  expect(side({ dx: 9, open: 'left' })).toBeNull()
  expect(side({ dx: 9, open: 'right' })).toBe('right')
  expect(side({ dx: -9, startX: 385, open: 'right' })).toBeNull()
})

it('measures the speed of the end of a movement', () => {
  const at = (...xs: number[]) => xs.map((x, i) => ({ x, time: i * 20 }))
  expect(liftSpeed(at(0, 10, 20, 30), 60)).toBeCloseTo(0.5)
  // Out for a long way, then back.
  expect(liftSpeed(at(0, 80, 160, 240, 230, 220, 210, 200, 190), 160)).toBeLessThan(0)
  expect(liftSpeed(at(0, 10, 20, 30), 200)).toBe(0)
})

it('opens a drawer past the middle, or by a flick', () => {
  expect(endsOpen(0.4, 0.1)).toBe(false)
  expect(endsOpen(0.6, -0.1)).toBe(true)
  expect(endsOpen(0.1, 0.6)).toBe(true)
  expect(endsOpen(0.9, -0.6)).toBe(false)
})
