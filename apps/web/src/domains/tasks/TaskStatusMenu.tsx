import { CheckCircleIcon, CircleHalfIcon, CircleIcon, type Icon } from '@phosphor-icons/react'
import type { ReactNode } from 'react'
import type { TaskStatus } from '../../api'
import { Menu, type MenuItem } from '../../ui/Menu'

/** From left to right on the board. */
export const statuses = ['todo', 'doing', 'done'] as const
export const statusNames: Record<TaskStatus, string> = { todo: 'To do', doing: 'Doing', done: 'Done' }
const icons: Record<TaskStatus, Icon> = { todo: CircleIcon, doing: CircleHalfIcon, done: CheckCircleIcon }

export function StatusIcon({ status }: { status: TaskStatus }) {
  const Icon = icons[status]
  return <Icon className="task-status-icon" data-status={status} weight={status === 'todo' ? 'bold' : 'fill'} />
}

export function statusItems(status: TaskStatus, change: (status: TaskStatus) => void): MenuItem[] {
  return statuses.map((next) => ({
    name: statusNames[next],
    icon: <StatusIcon status={next} />,
    pressed: next === status,
    run: () => change(next),
  }))
}

/** The status of a task, which opens the choice of another one. */
export function TaskStatusMenu({
  title,
  status,
  change,
  children,
}: {
  title: string
  status: TaskStatus
  change: (status: TaskStatus) => void
  /** Beside the icon. */
  children?: ReactNode
}) {
  return (
    <Menu
      align="left"
      className={children ? 'task-status labelled' : 'task-status'}
      label={`Status of ${title}: ${statusNames[status]}`}
      items={statusItems(status, change)}
    >
      <StatusIcon status={status} />
      {children}
    </Menu>
  )
}
