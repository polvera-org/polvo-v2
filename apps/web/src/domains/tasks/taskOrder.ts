import type { TaskStatus, TaskSummary } from '../../api'

const step = 1000

const ordersOf = (tasks: TaskSummary[]) => tasks.flatMap(({ order }) => (order === undefined ? [] : [order]))
export const inStatus = (tasks: TaskSummary[], status: TaskStatus) => tasks.filter((task) => task.status === status)

/** The number that puts a task under all that have one. */
export const lastOrder = (tasks: TaskSummary[], status: TaskStatus) => {
  const orders = ordersOf(inStatus(tasks, status))
  return orders.length ? Math.floor(Math.max(...orders)) + step : step
}

/** The new numbers when the task at `from` goes to `to`, first to last. One is enough where there is room for it. */
export function moveOrders(tasks: TaskSummary[], from: number, to: number): { id: string; order: number }[] {
  const moved = [...tasks]
  const [task] = moved.splice(from, 1)
  const above = moved[to - 1]?.order
  const below = moved[to]?.order
  moved.splice(to, 0, task)
  if (to === 0) return [{ id: task.id, order: below === undefined ? step : below - step }]
  if (above !== undefined) {
    const order = below === undefined ? above + step : (above + below) / 2
    if (order > above && (below === undefined || order < below)) return [{ id: task.id, order }]
  }
  // Everything that has a number, and what stands above the task, gets a new one.
  const last = Math.max(to, moved.findLastIndex(({ order }) => order !== undefined))
  return moved
    .slice(0, last + 1)
    .map(({ id, order }, i) => ({ id, old: order, order: step * (i + 1) }))
    .filter(({ id, old, order }) => id === task.id || old !== order)
    .map(({ id, order }) => ({ id, order }))
}

/** Puts a changed or new task where the server will list it: under the last one with a number, or first in done. */
export function placeTask(tasks: TaskSummary[], task: TaskSummary): TaskSummary[] {
  const others = tasks.filter(({ id }) => id !== task.id)
  const same = (other: TaskSummary) => other.status === task.status
  const after =
    task.status === 'done' ? -1 : others.findLastIndex((other) => same(other) && other.order !== undefined)
  const first = others.findIndex(same)
  const at = after >= 0 ? after + 1 : first >= 0 ? first : others.length
  return [...others.slice(0, at), task, ...others.slice(at)]
}
