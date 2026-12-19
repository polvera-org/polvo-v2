import type { Task, State } from './flow'

const pitch = 80
const height = 42

export function workPlanLayout(tasks: Task[], folded: string[]) {
  const rows: Task[][] = []
  for (const task of tasks) (rows[task.rank] ??= []).push(task)
  const positions = new Map<string, { x: number; y: number; bottom: number }>()
  let totalHeight = 0
  const lines = rows
    .map((row) => {
      const phase = row[0].phase
      const group = tasks.filter((t) => t.phase === phase)
      const uniform = row.every((t) => t.phase === phase)
      const rank = row[0].rank
      const first = uniform && !rows[rank - 1]?.every((t) => t.phase === phase)
      const canFold =
        first &&
        group.every((t) => t.state === 'Done' && t.rank >= rank) &&
        rows
          .slice(rank, 1 + Math.max(...group.map((t) => t.rank)))
          .every((r) => r.every((t) => t.phase === phase))
      const collapsed = uniform && folded.includes(phase)
      const rowHeight = collapsed ? 30 : pitch
      return { row, phase, uniform, first, canFold, collapsed, group, rowHeight }
    })
    .filter((line) => !line.collapsed || line.first)
  lines.forEach(({ collapsed, group, row, rowHeight }) => {
    const y = totalHeight + (collapsed ? 0 : pitch - height)
    totalHeight += rowHeight
    const bottom = totalHeight
    if (collapsed) group.forEach((task) => positions.set(task.id, { x: 50, y, bottom }))
    else row.forEach((task, j) => positions.set(task.id, { x: (100 * (j + 0.5)) / row.length, y, bottom }))
  })
  const paths = new Map<string, State>()
  for (const task of tasks) {
    const end = positions.get(task.id)!
    for (const dep of task.depends_on) {
      const start = positions.get(dep)!
      if (start.y === end.y) continue
      const top = start.bottom,
        bottom = end.y,
        mid = (top + bottom) / 2
      const side = start.x < 50 ? 1 : 99
      const path =
        bottom - top > pitch
          ? `M${start.x} ${top} v12 H${side} V${bottom - 12} H${end.x} V${bottom}`
          : `M${start.x} ${top} C${start.x} ${mid + 6} ${end.x} ${mid - 6} ${end.x} ${bottom}`
      paths.set(path, task.state)
    }
  }
  return {
    lines,
    paths,
    totalHeight,
    width: Math.max(...lines.map((l) => (l.collapsed ? 1 : l.row.length))) * 120,
  }
}

export type WorkPlanLayout = ReturnType<typeof workPlanLayout>