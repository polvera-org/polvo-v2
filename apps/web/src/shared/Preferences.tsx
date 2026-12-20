import { lazy, Suspense, useEffect, useRef, useState, type ReactNode, type ComponentProps } from 'react'
import { createPortal } from 'react-dom'
import { CheckIcon, XIcon } from '@phosphor-icons/react'
import { Avatar } from './Avatar'
import type { Agent } from './model'
import { Button } from '../ui/Button'

const RichEditor = lazy(() => import('./MarkdownEditor').then((m) => ({ default: m.MarkdownEditor })))
export function MarkdownEditor(props: ComponentProps<typeof RichEditor>) {
  return (
    <Suspense fallback={<p>Loading editor…</p>}>
      <RichEditor {...props} />
    </Suspense>
  )
}

export function Sheet({
  title,
  close,
  children,
  wide = false,
}: {
  title: string
  close: () => void
  children: ReactNode
  wide?: boolean
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])
  return createPortal(
    <dialog
      className={'pref-sheet' + (wide ? ' wide' : '')}
      aria-label={title}
      ref={ref}
      onCancel={close}
      onClick={(e) => {
        if (e.target === ref.current) close()
      }}
      onKeyDown={(e) => e.stopPropagation()}
    >
      <div>
        <header>
          <h2>{title}</h2>
          <Button aria-label="Close" variant="tool" onClick={close}>
            <XIcon />
          </Button>
        </header>
        {children}
      </div>
    </dialog>,
    document.body,
  )
}
export function Actions({
  cancel,
  label = 'Save',
  disabled = false,
  onSave,
}: {
  cancel: () => void
  label?: string
  disabled?: boolean
  onSave?: () => void
}) {
  return (
    <footer className="pref-actions">
      <Button variant="quiet" onClick={cancel}>
        Cancel
      </Button>
      <Button
        variant="primary"
        disabled={disabled}
        type={onSave ? 'button' : 'submit'}
        onClick={onSave}
      >
        {label}
      </Button>
    </footer>
  )
}
export function Faces({ agents }: { agents: Agent[] }) {
  return (
    <span className="pref-faces" title={agents.map((a) => a.name).join(', ')}>
      {agents.slice(0, 4).map((a) => (
        <Avatar agent={a} key={a.id} size={27} framed />
      ))}
      {agents.length > 4 ? `+${agents.length - 4}` : !agents.length ? 'Unassigned' : null}
    </span>
  )
}
export function toggleId(ids: string[], id: string) {
  return ids.includes(id) ? ids.filter((v) => v !== id) : [...ids, id]
}
export function AgentAccess({
  agents,
  ids,
  change,
}: {
  agents: Agent[]
  ids: string[]
  change: (ids: string[]) => void
}) {
  return (
    <div className="pref-stack">
      <strong>Assigned agents</strong>
      <div className="agent-picks">
        {agents.map((a) => (
          <Button
            key={a.id}
            aria-pressed={ids.includes(a.id)}
            className={ids.includes(a.id) ? 'chosen' : ''}
            onClick={() => change(toggleId(ids, a.id))}
          >
            <Avatar agent={a} size={23} />
            {a.name}
            {ids.includes(a.id) && <CheckIcon />}
          </Button>
        ))}
      </div>
    </div>
  )
}
export type Resource = { id: string; name: string; description: string }
export { Grants } from './Grants'
