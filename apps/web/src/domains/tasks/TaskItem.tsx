import {
  ArrowDownIcon,
  ArrowLineUpIcon,
  ArrowUpIcon,
  ChatCircleIcon,
  DotsSixVerticalIcon,
  DotsThreeIcon,
  WarningIcon,
} from '@phosphor-icons/react'
import type { TaskStatus, TaskSummary } from '../../api'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Menu, type MenuItem } from '../../ui/Menu'
import { age } from '../workspace/sidebarShared'
import { TaskAssignee } from './TaskAssignee'
import { statuses, statusItems, TaskStatusMenu } from './TaskStatusMenu'

/** A task as a row of the list or a card of the board. */
export function TaskItem({
  task,
  agents,
  at,
  count,
  current,
  unsaved,
  grip,
  open,
  openFile,
  move,
  setStatus,
}: {
  task: TaskSummary
  agents: Agent[]
  /** Its place among the `count` tasks of its status. */
  at: number
  count: number
  /** Whether it is the open task. */
  current: boolean
  /** Whether a change to it waits to be saved. */
  unsaved: boolean
  /** On a touch screen, its actions are behind a handle that a finger also drags it by. */
  grip?: boolean
  open: (id: string) => void
  openFile: (id: string) => void
  /** Moves it to a place in its status. */
  move: (task: TaskSummary, to: number) => void
  setStatus: (task: TaskSummary, status: TaskStatus) => void
}) {
  const { status } = task
  const last = count - 1
  // Done tasks go by time.
  const moves: MenuItem[] =
    status === 'done'
      ? []
      : [
          { name: 'Move to top', icon: <ArrowLineUpIcon />, disabled: !at, run: () => move(task, 0) },
          { name: 'Move up', icon: <ArrowUpIcon />, disabled: !at, run: () => move(task, at - 1) },
          { name: 'Move down', icon: <ArrowDownIcon />, disabled: at === last, run: () => move(task, at + 1) },
        ]
  return (
    <li
      data-task={task.id}
      data-status={status}
      onKeyDown={(event) => {
        if (!event.altKey) return
        const step = { ArrowUp: -1, ArrowDown: 1 }[event.key]
        const side = { ArrowLeft: -1, ArrowRight: 1 }[event.key]
        if (!step && !side) return
        event.preventDefault()
        if (step) return move(task, at + step)
        const next = statuses[statuses.indexOf(status) + side!]
        if (next) setStatus(task, next)
      }}
    >
      <TaskStatusMenu title={task.title} status={status} change={(next) => setStatus(task, next)} />
      <Button
        className="task-name"
        aria-current={current || undefined}
        aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown Alt+ArrowLeft Alt+ArrowRight"
        onClick={() => open(task.id)}
      >
        {task.title}
      </Button>
      <div className="task-facts">
        {unsaved && <span className="task-unsaved">Not saved</span>}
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
        {task.assignee && <TaskAssignee assignee={task.assignee} agents={agents} open={() => open(task.id)} />}
        <time className="task-meta" dateTime={task.updated_at}>
          {age(Date.parse(task.updated_at))}
        </time>
        <Menu
          className="task-more"
          label={`Actions for ${task.title}`}
          items={[...moves, ...statusItems(status, (next) => setStatus(task, next))]}
        >
          {grip && <DotsSixVerticalIcon className="task-grip" size={18} weight="bold" />}
          <DotsThreeIcon size={18} weight="bold" />
        </Menu>
      </div>
    </li>
  )
}

/** The button that opens a task in the list or on the board. */
export const taskButton = (id: string) =>
  document.querySelector<HTMLButtonElement>(`[data-task="${CSS.escape(id)}"] .task-name`)
