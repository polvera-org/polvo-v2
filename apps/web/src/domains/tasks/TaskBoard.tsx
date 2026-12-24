import { useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import type { TaskStatus, TaskSummary } from '../../api'
import { Button } from '../../ui/Button'
import { Segments } from '../../ui/Segments'
import { TaskItem } from './TaskItem'
import { recent, type TasksProps } from './TaskList'
import { inStatus } from './taskOrder'
import { statuses, statusNames } from './TaskStatusMenu'
import { useCardDrag } from './useCardDrag'
import { useSlidingTasks } from './useSlidingTasks'
import { useTaskMoves } from './useTaskMoves'

/** The tasks as cards in a column for each status. A phone shows one column at a time. */
export function TaskBoard({
  tasks,
  agents,
  current,
  compact,
  column,
  setColumn,
  open,
  openFile,
  place,
  setStatus,
  unsaved,
}: TasksProps & {
  compact: boolean
  /** The column that a phone shows. */
  column: TaskStatus
  setColumn: (column: TaskStatus) => void
}) {
  const board = useRef<HTMLDivElement>(null)
  const [allDone, showAllDone] = useState(false)
  // The cards stay as they are during a drag, whatever changes on disk.
  const [held, hold] = useState<TaskSummary[] | null>(null)
  const shown = held ?? tasks
  const moves = useTaskMoves(shown, place, setStatus)
  const { spots, slide } = useSlidingTasks(board, shown, allDone, compact && column)
  useCardDrag(board, spots, {
    lift: () => hold(tasks),
    land(id, to) {
      flushSync(() => {
        hold(null)
        if (to) moves.drop(id, to.status, to.above)
      })
      // Also when the cards are the same as before.
      slide()
    },
  })

  return (
    <>
      {compact && (
        <Segments
          label="Column"
          options={statuses.map((status) => ({
            value: status,
            name: statusNames[status],
            count: inStatus(shown, status).length,
          }))}
          value={column}
          choose={setColumn}
        />
      )}
      <div ref={board} className="task-board">
        {statuses
          .filter((status) => !compact || status === column)
          .map((status) => {
            const group = inStatus(shown, status)
            const cards = status === 'done' && !allDone ? group.slice(0, recent) : group
            return (
              <section key={status} data-column={status} aria-label={statusNames[status]}>
                {!compact && (
                  <h2>
                    {statusNames[status]} <small>{group.length}</small>
                  </h2>
                )}
                <div className="task-column">
                  <ul className="task-cards">
                    {cards.map((task, at) => (
                      <TaskItem
                        key={task.id}
                        task={task}
                        agents={agents}
                        at={at}
                        count={group.length}
                        current={task.id === current}
                        unsaved={unsaved.has(task.id)}
                        grip={!compact || status !== 'done'}
                        open={open}
                        openFile={openFile}
                        move={moves.move}
                        setStatus={moves.setStatus}
                      />
                    ))}
                  </ul>
                  {cards.length < group.length && (
                    <Button variant="link" className="task-all" onClick={() => showAllDone(true)}>
                      Show all ({group.length})
                    </Button>
                  )}
                </div>
              </section>
            )
          })}
        <p className="task-moved" role="status">
          {moves.said}
        </p>
      </div>
    </>
  )
}
