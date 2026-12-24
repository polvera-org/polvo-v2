import { useRef, useState } from 'react'
import type { TaskStatus, TaskSummary } from '../../api'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'
import { TaskItem } from './TaskItem'
import { inStatus } from './taskOrder'
import { statusNames } from './TaskStatusMenu'
import { useSlidingTasks } from './useSlidingTasks'
import { useTaskMoves, type PlaceTask } from './useTaskMoves'

const sections = ['doing', 'todo', 'done'] as const
/** Done tasks that show at first. */
export const recent = 10

/** What the list and the board get. */
export type TasksProps = {
  tasks: TaskSummary[]
  agents: Agent[]
  /** The open task. */
  current: string | null
  open: (id: string) => void
  openFile: (id: string) => void
  place: PlaceTask
  setStatus: (id: string, status: TaskStatus) => void
  /** The tasks with a change that waits to be saved. */
  unsaved: ReadonlySet<string>
}

/** The tasks by status, first priority first. */
export function TaskList({ tasks, agents, current, open, openFile, place, setStatus, unsaved }: TasksProps) {
  const list = useRef<HTMLDivElement>(null)
  const [allDone, showAllDone] = useState(false)
  const moves = useTaskMoves(tasks, place, setStatus)
  useSlidingTasks(list, tasks, allDone)

  return (
    <div ref={list} className="task-list">
      {sections.map((status) => {
        const group = inStatus(tasks, status)
        if (!group.length) return null
        const shown = status === 'done' && !allDone ? group.slice(0, recent) : group
        return (
          <section key={status} aria-label={statusNames[status]}>
            <h2>
              {statusNames[status]} <small>{group.length}</small>
            </h2>
            <ul>
              {shown.map((task, at) => (
                <TaskItem
                  key={task.id}
                  task={task}
                  agents={agents}
                  at={at}
                  count={group.length}
                  current={task.id === current}
                  unsaved={unsaved.has(task.id)}
                  open={open}
                  openFile={openFile}
                  move={moves.move}
                  setStatus={moves.setStatus}
                />
              ))}
            </ul>
            {shown.length < group.length && (
              <Button variant="link" className="task-all" onClick={() => showAllDone(true)}>
                Show all ({group.length})
              </Button>
            )}
          </section>
        )
      })}
      <p className="task-moved" role="status">
        {moves.said}
      </p>
    </div>
  )
}
