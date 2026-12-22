import { useLayoutEffect, useRef, useState } from 'react'
import type { TaskStatus, TaskSummary } from '../../api'
import { taskButton } from './TaskItem'
import { inStatus } from './taskOrder'
import { statusNames } from './TaskStatusMenu'

/** Puts a task right under the last of the tasks `above` that is still there. */
export type PlaceTask = (id: string, status: TaskStatus, above: string[]) => void

/** Moves tasks. The one that moved keeps the focus, and `said` tells where it is now. */
export function useTaskMoves(
  tasks: TaskSummary[],
  place: PlaceTask,
  changeStatus: (id: string, status: TaskStatus) => void,
) {
  const [said, say] = useState('')
  const moved = useRef<{ id: string; dragged: boolean } | null>(null)
  useLayoutEffect(() => {
    const last = moved.current
    moved.current = null
    const task = tasks.find(({ id }) => id === last?.id)
    if (!task) return
    // In another status it is a new element. After a drag it is in sight already, and needs no ring.
    const how = last!.dragged ? { preventScroll: true, focusVisible: false } : {}
    taskButton(task.id)?.focus(how)
    const group = inStatus(tasks, task.status)
    say(`${task.title}, ${statusNames[task.status]}, ${group.indexOf(task) + 1} of ${group.length}`)
  }, [tasks])

  return {
    said,
    move(task: TaskSummary, to: number) {
      const group = inStatus(tasks, task.status)
      if (task.status === 'done' || to < 0 || to >= group.length || group[to] === task) return
      moved.current = { id: task.id, dragged: false }
      const others = group.filter((other) => other !== task)
      place(
        task.id,
        task.status,
        others.slice(0, to).map(({ id }) => id),
      )
    },
    setStatus(task: TaskSummary, status: TaskStatus) {
      if (task.status !== status) moved.current = { id: task.id, dragged: false }
      changeStatus(task.id, status)
    },
    /** After a drag. */
    drop(id: string, status: TaskStatus, above: string[]) {
      moved.current = { id, dragged: true }
      place(id, status, above)
    },
  }
}
