import { expect, it } from 'vitest'
import type { TaskStatus, TaskSummary } from '../../api'
import { lastOrder, moveOrders, placeTask } from './taskOrder'

const task = (id: string, order?: number, status: TaskStatus = 'todo'): TaskSummary => ({
  id,
  title: id,
  status,
  order,
  updated_at: '',
  comments: 0,
})
const ids = (tasks: TaskSummary[]) => tasks.map(({ id }) => id).join('')
const list = [task('a', 1000), task('b', 2000), task('c', 3000)]

it('writes one number where there is room', () => {
  expect(moveOrders(list, 2, 0)).toEqual([{ id: 'c', order: 0 }])
  expect(moveOrders(list, 2, 1)).toEqual([{ id: 'c', order: 1500 }])
  expect(moveOrders(list, 0, 1)).toEqual([{ id: 'a', order: 2500 }])
  expect(moveOrders(list, 0, 2)).toEqual([{ id: 'a', order: 4000 }])
  expect(moveOrders([task('a'), task('b')], 1, 0)).toEqual([{ id: 'b', order: 1000 }])
  expect(moveOrders([task('a', 5), task('b'), task('c')], 2, 1)).toEqual([{ id: 'c', order: 1005 }])
})

it('puts a task from another status between two', () => {
  const group = [...list, task('x', 7000, 'doing')]
  expect(moveOrders(group, 3, 0)).toEqual([{ id: 'x', order: 0 }])
  expect(moveOrders(group, 3, 1)).toEqual([{ id: 'x', order: 1500 }])
  expect(moveOrders(group, 3, 3)).toEqual([{ id: 'x', order: 4000 }])
  expect(moveOrders([task('x', 7000, 'doing')], 0, 0)).toEqual([{ id: 'x', order: 1000 }])
})

it('numbers the tasks again where there is none', () => {
  // Without a number above, or between two equal ones.
  expect(moveOrders([task('a'), task('b'), task('c'), task('d')], 3, 2)).toEqual([
    { id: 'a', order: 1000 },
    { id: 'b', order: 2000 },
    { id: 'd', order: 3000 },
  ])
  expect(moveOrders([task('a', 7), task('b', 7), task('c', 9)], 2, 1)).toEqual([
    { id: 'a', order: 1000 },
    { id: 'c', order: 2000 },
    { id: 'b', order: 3000 },
  ])
})

it('puts a task under the ones with a number', () => {
  expect(lastOrder([], 'todo')).toBe(1000)
  expect(lastOrder([...list, task('d'), task('e', 9000, 'doing')], 'todo')).toBe(4000)
  expect(ids(placeTask([task('x', 1, 'doing'), ...list, task('d')], task('n', 4000)))).toBe('xabcnd')
  expect(ids(placeTask([...list, task('y', undefined, 'done')], task('a', undefined, 'done')))).toBe('bcay')
  expect(ids(placeTask(list, task('b', 1000, 'doing')))).toBe('acb')
})
