import { expect, it } from 'vitest'
import { inOrder, placesOf, stoodStill } from './useRowsInPlace'

const rows = (ids: string) => [...ids].map((id) => ({ id }))
const ids = (list: { id: string }[]) => list.map(({ id }) => id).join('')

it('rows keep the order they had, and new ones go to the end', () => {
  // The server has the newest first: x is new, and c wrote again.
  expect(ids(inOrder(rows('xcab'), ['a', 'b', 'c']))).toBe('abcx')
  // Two new ones stay as the server has them, and one that is gone leaves no hole.
  expect(ids(inOrder(rows('yxac'), ['a', 'b', 'c']))).toBe('acyx')
  expect(ids(inOrder(rows('ba'), []))).toBe('ba')
})

it('a click counts only on a row that stood still for a moment', () => {
  const first = placesOf([['a', 0], ['b', 60]], new Map(), 1000)
  expect(stoodStill(first.get('a'), 1499)).toBe(false)
  expect(stoodStill(first.get('a'), 1500)).toBe(true)

  // A new row pushes b down, and a stays where it was.
  const next = placesOf([['a', 0], ['x', 60], ['b', 120]], first, 2000)
  expect(stoodStill(next.get('a'), 2001)).toBe(true)
  expect(stoodStill(next.get('x'), 2001)).toBe(false)
  expect(stoodStill(next.get('b'), 2001)).toBe(false)
  // Shown again without a change, it goes on standing still.
  const same = placesOf([['a', 0], ['x', 60], ['b', 120]], next, 2400)
  expect(stoodStill(same.get('b'), 2500)).toBe(true)
  // A row that is not shown is not clicked.
  expect(stoodStill(same.get('z'), 9999)).toBe(false)
})
