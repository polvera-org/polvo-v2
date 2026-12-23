import type { Flow } from './flow'

export function planPercent(done: number, total: number): number {
  if (total <= 0) return 0
  return Math.round((100 * done) / total)
}

export function flowPercent(flow: Flow): number {
  return planPercent(flow.tasks.filter((t) => t.state === 'Done').length, flow.tasks.length)
}
