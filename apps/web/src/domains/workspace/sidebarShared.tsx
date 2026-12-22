import type { DragEvent, ReactNode } from 'react'
import { PlusIcon, DotsThreeIcon, PencilSimpleIcon } from '@phosphor-icons/react'
import { type Agent, type Item } from '../../shared/model'
import './sidebar.css'
import { Button } from '../../ui/Button'
import { Menu } from '../../ui/Menu'

export function draggable(item: Item) {
  return {
    draggable: true,
    onDragStart: (e: DragEvent) => {
      e.dataTransfer.setData('application/x-polvo-item', JSON.stringify(item))
      e.dataTransfer.effectAllowed = 'copyMove'
    },
  }
}
export function RailButton({
  title,
  label,
  disabled,
  click,
  children,
}: {
  title: string
  /** Words beside the icon, where there is room for them. */
  label?: string | false
  disabled?: boolean
  click: () => void
  children: ReactNode
}) {
  return (
    <Button
      variant="tool"
      className={label ? 'labelled' : undefined}
      aria-label={title}
      title={title}
      disabled={disabled}
      onClick={click}
    >
      {children}
      {label}
    </Button>
  )
}
export function age(updated: number) {
  if (!updated) return ''
  const min = Math.floor((Date.now() - updated) / 60000)
  return min < 1
    ? 'now'
    : min < 60
      ? `${min}m`
      : min < 1440
        ? `${Math.floor(min / 60)}h`
        : `${Math.floor(min / 1440)}d`
}
export const statusLabels = {
  working: 'Working',
  ready: 'Ready',
  attention: 'Needs your attention',
  idle: 'Idle',
}
export function Status({ status }: { status: Agent['status'] }) {
  const label = statusLabels[status]
  return (
    <span className="agent-status" data-status={status} role="img" title={label} aria-label={label}>
      {status === 'working' && (
        <>
          <i />
          <i />
          <i />
        </>
      )}
    </span>
  )
}
export function AgentMenu({ name, create, edit }: { name: string; create: () => void; edit: () => void }) {
  return (
    <Menu
      label={`Actions for ${name}`}
      items={[
        { name: 'Create new chat', icon: <PlusIcon />, run: create },
        { name: `Edit ${name}`, icon: <PencilSimpleIcon />, run: edit },
      ]}
    >
      <DotsThreeIcon size={20} weight="bold" />
    </Menu>
  )
}
