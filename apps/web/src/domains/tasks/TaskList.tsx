import {
  ArrowDownIcon,
  ArrowLineUpIcon,
  ArrowUpIcon,
  ChatCircleIcon,
  DotsThreeIcon,
  WarningIcon,
} from '@phosphor-icons/react'
import { useLayoutEffect, useRef, useState, type RefObject } from 'react'
import type { TaskStatus, TaskSummary } from '../../api'
import { Button } from '../../ui/Button'
import { Menu, type MenuItem } from '../../ui/Menu'
import { age } from '../workspace/sidebarShared'
import { inStatus } from './taskOrder'
import { statusItems, statusNames, TaskStatusMenu } from './TaskStatusMenu'

const sections = ['doing', 'todo', 'done'] as const
/** Done tasks that show at first. */
const recent = 10

/** The tasks by status, first priority first. */
export function TaskList({
  tasks,
  current,
  open,
  openFile,
  move,
  setStatus,
}: {
  tasks: TaskSummary[]
  /** The open task. */
  current: string | null
  open: (id: string) => void
  openFile: (id: string) => void
  /** Moves a task to a place in its status. */
  move: (id: string, to: number) => void
  setStatus: (id: string, status: TaskStatus) => void
}) {
  const list = useRef<HTMLDivElement>(null)
  const [allDone, showAllDone] = useState(false)
  const [moved, setMoved] = useState('')
  useSlidingRows(list, tasks, allDone)

  // A row in another status is a new element, so it needs the focus again.
  const refocus = useRef<string | null>(null)
  useLayoutEffect(() => {
    if (refocus.current) taskRow(refocus.current)?.focus()
    refocus.current = null
  }, [tasks])

  const change = (task: TaskSummary, status: TaskStatus) => {
    if (task.status !== status) refocus.current = task.id
    setStatus(task.id, status)
  }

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
              {shown.map((task, at) => {
                const last = group.length - 1
                const moveTo = (to: number) => {
                  if (status === 'done' || to < 0 || to > last || to === at) return
                  move(task.id, to)
                  setMoved(`${task.title}: ${to + 1} of ${group.length}`)
                }
                const moves: MenuItem[] =
                  status === 'done'
                    ? []
                    : [
                        { name: 'Move to top', icon: <ArrowLineUpIcon />, disabled: !at, run: () => moveTo(0) },
                        { name: 'Move up', icon: <ArrowUpIcon />, disabled: !at, run: () => moveTo(at - 1) },
                        {
                          name: 'Move down',
                          icon: <ArrowDownIcon />,
                          disabled: at === last,
                          run: () => moveTo(at + 1),
                        },
                      ]
                return (
                  <li
                    key={task.id}
                    data-task={task.id}
                    data-status={status}
                    onKeyDown={(event) => {
                      const step = { ArrowUp: -1, ArrowDown: 1 }[event.key]
                      if (!step || !event.altKey) return
                      event.preventDefault()
                      moveTo(at + step)
                    }}
                  >
                    <TaskStatusMenu title={task.title} status={status} change={(next) => change(task, next)} />
                    <Button
                      className="task-name"
                      aria-current={task.id === current || undefined}
                      aria-keyshortcuts={status === 'done' ? undefined : 'Alt+ArrowUp Alt+ArrowDown'}
                      onClick={() => open(task.id)}
                    >
                      {task.title}
                    </Button>
                    {task.unknown_status && (
                      <Button
                        className="task-check"
                        aria-label="Check this file"
                        title={`Unknown status “${task.unknown_status}”`}
                        onClick={() => openFile(task.id)}
                      >
                        <WarningIcon /> <span>Check this file</span>
                      </Button>
                    )}
                    {task.comments > 0 && (
                      <span className="task-meta" title={`${task.comments} comment${task.comments === 1 ? '' : 's'}`}>
                        <ChatCircleIcon /> {task.comments}
                      </span>
                    )}
                    <time className="task-meta" dateTime={task.updated_at}>
                      {age(Date.parse(task.updated_at))}
                    </time>
                    <Menu
                      className="task-more"
                      label={`Actions for ${task.title}`}
                      items={[...moves, ...statusItems(status, (next) => change(task, next))]}
                    >
                      <DotsThreeIcon size={18} weight="bold" />
                    </Menu>
                  </li>
                )
              })}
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
        {moved}
      </p>
    </div>
  )
}

/** The button that opens a task in the list. */
export const taskRow = (id: string) =>
  document.querySelector<HTMLButtonElement>(`.task-list [data-task="${CSS.escape(id)}"] .task-name`)

/** Rows slide from where they were to where they are now, whenever `rows` change. */
function useSlidingRows(list: RefObject<HTMLElement | null>, ...rows: unknown[]) {
  const tops = useRef(new Map<string, number>())
  useLayoutEffect(() => {
    const before = tops.current
    tops.current = new Map()
    const style = getComputedStyle(list.current!)
    const timing = {
      duration: parseFloat(style.getPropertyValue('--slide-time')) * 1000,
      easing: style.getPropertyValue('--ease'),
    }
    for (const row of list.current!.querySelectorAll<HTMLElement>('[data-task]')) {
      const id = row.dataset.task!
      const top = row.offsetTop
      const old = before.get(id)
      tops.current.set(id, top)
      if (old === top) continue
      if (old !== undefined) row.animate({ transform: [`translateY(${old - top}px)`, 'none'] }, timing)
      else if (before.size) row.animate({ opacity: [0, 1] }, timing)
    }
  }, rows)
}
