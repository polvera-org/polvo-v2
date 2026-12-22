import { useId, useRef, type DragEvent, type ReactNode } from 'react'
import { PlusIcon, DotsThreeIcon, PencilSimpleIcon } from '@phosphor-icons/react'
import { type Agent, type Item } from '../../shared/model'
import './sidebar.css'
import { Button } from '../../ui/Button'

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
  const id = useId()
  const menu = useRef<HTMLDivElement>(null)
  return (
    <>
      <Button
        variant="tool" className="agent-more"
        aria-label={`Actions for ${name}`}
        popoverTarget={id}
        onClick={(event) => {
          const rect = event.currentTarget.getBoundingClientRect()
          const popup = menu.current!
          popup.style.left = `${Math.max(6, Math.min(rect.right - 192, innerWidth - 198))}px`
          popup.style.top = `${rect.bottom + 98 > innerHeight ? rect.top - 94 : rect.bottom + 3}px`
        }}
      >
        <DotsThreeIcon size={20} weight="bold" />
      </Button>
      <div ref={menu} id={id} popover="auto" className="agent-menu" aria-label={`${name} actions`}>
        <Button
          onClick={() => {
            menu.current?.hidePopover()
            create()
          }}
        >
          <PlusIcon />
          Create new chat
        </Button>
        <Button
          onClick={() => {
            menu.current?.hidePopover()
            edit()
          }}
        >
          <PencilSimpleIcon />
          <span>Edit {name}</span>
        </Button>
      </div>
    </>
  )
}
