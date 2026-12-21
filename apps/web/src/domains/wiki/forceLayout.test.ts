import { expect, it } from 'vitest'
import { settle, start, step, type Edge, type Point } from './forceLayout'

const points = (count: number) => Array.from({ length: count }, (_, i) => start(i))
const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y)

function settled(count: number, edges: Edge[] = []) {
  const all = points(count)
  const degree = all.map((_, i) => edges.filter((edge) => edge.includes(i)).length)
  settle(all, edges, degree)
  return all
}

it('gives the same finite picture each time, for any number of notes', () => {
  for (const count of [0, 1, 2, 300]) {
    const edges = Array.from({ length: Math.max(0, count - 1) }, (_, i): Edge => [i + 1, i >> 1])
    const first = settled(count, edges)
    expect(first).toEqual(settled(count, edges))
    expect(first.every(({ x, y }) => Number.isFinite(x) && Number.isFinite(y))).toBe(true)
  }
})

it('puts linked notes nearer than unlinked ones', () => {
  const [a, b, c] = settled(3, [[0, 1]])
  expect(distance(a, b)).toBeLessThan(distance(a, c))
  expect(distance(a, b)).toBeLessThan(distance(b, c))
})

it('keeps a hub with 200 links together', () => {
  const all = settled(201, Array.from({ length: 200 }, (_, i): Edge => [0, i + 1]))
  expect(Math.max(...all.map((point) => distance(all[0], point)))).toBeLessThan(1_000)
})

it('separates notes that start in the same place', () => {
  const all: Point[] = [start(0), start(0)]
  step(all, [], [0, 0], 1)
  expect(distance(all[0], all[1])).toBeGreaterThan(0)
})

it('does not move a fixed note', () => {
  const all = points(3)
  all[1].fixed = true
  const { x, y } = all[1]
  settle(all, [[0, 1]], [1, 1, 0])
  expect(all[1]).toMatchObject({ x, y })
})
