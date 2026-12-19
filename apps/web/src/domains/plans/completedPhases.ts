import type { Task } from './flow'

export function completedPhases(tasks: Task[]): string[] {
  const phases = [...new Set(tasks.map((task) => task.phase))]
  return phases.filter((phase) => {
    const group = tasks.filter((task) => task.phase === phase)
    return group.length > 0 && group.every((task) => task.state === 'Done')
  })
}
