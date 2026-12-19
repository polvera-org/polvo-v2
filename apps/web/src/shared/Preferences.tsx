import { lazy, Suspense, useEffect, useRef, useState, type ReactNode, type ComponentProps } from 'react'
import { createPortal } from 'react-dom'
import { ArrowUpRightIcon, CheckIcon, PlusIcon, XIcon } from '@phosphor-icons/react'
import { Avatar } from './Avatar'
import type { Agent } from './model'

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
          <button type="button" aria-label="Close" className="tool" onClick={close}>
            <XIcon />
          </button>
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
      <button className="quiet" type="button" onClick={cancel}>
        Cancel
      </button>
      <button
        className="primary"
        disabled={disabled}
        type={onSave ? 'button' : 'submit'}
        onClick={onSave}
      >
        {label}
      </button>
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
          <button
            type="button"
            key={a.id}
            aria-pressed={ids.includes(a.id)}
            className={ids.includes(a.id) ? 'chosen' : ''}
            onClick={() => change(toggleId(ids, a.id))}
          >
            <Avatar agent={a} size={23} />
            {a.name}
            {ids.includes(a.id) && <CheckIcon />}
          </button>
        ))}
      </div>
    </div>
  )
}
export type Resource = { id: string; name: string; description: string }
export function Grants({
  kind,
  items,
  ids,
  change,
  create,
  inspect,
}: {
  inspect?: (id: string) => void
  kind: 'skill' | 'credential'
  items: Resource[]
  ids: string[]
  change: (ids: string[]) => void
  create: () => void
}) {
  const [picking, pick] = useState(false),
    [query, search] = useState('')
  const choices = items.filter((i) =>
    `${i.name} ${i.description}`.toLowerCase().includes(query.toLowerCase()),
  )
  const label = kind === 'skill' ? 'Skills' : 'Credentials'
  return (
    <section className="pref-group">
      <div className="pref-heading">
        <h3>{label}</h3>
        <button
          type="button"
          className="quiet"
          onClick={() => {
            search('')
            pick(true)
          }}
        >
          <PlusIcon />
          Add {kind}
        </button>
      </div>
      {!ids.length && <p>No {label.toLowerCase()} assigned.</p>}
      {ids.map((id) => {
        const r = items.find((i) => i.id === id)
        return (
          <div className="pref-row" key={id}>
            <div className="pref-copy">
              <strong>{r?.name ?? id}</strong>
              <small>{r?.description ?? 'Unavailable in this space'}</small>
            </div>
            {inspect && r && (
              <button
                type="button"
                className="tool"
                title={`Open ${r.name}`}
                aria-label={`Open ${r.name}`}
                onClick={() => inspect(id)}
              >
                <ArrowUpRightIcon />
              </button>
            )}
            <button
              type="button"
              className="tool"
              aria-label={`Remove ${r?.name ?? id}`}
              onClick={() => change(toggleId(ids, id))}
            >
              <XIcon />
            </button>
          </div>
        )
      })}
      {kind === 'credential' && (
        <p>
          Agents can use assigned services without asking. The proxy sends secrets directly to each
          service. Git runs separately in the sandbox.
        </p>
      )}
      {picking && (
        <Sheet title={`Add ${kind}`} close={() => pick(false)}>
          <div className="pref-stack">
            <input
              aria-label={`Search ${label.toLowerCase()}`}
              placeholder={`Search ${label.toLowerCase()}…`}
              value={query}
              onChange={(e) => search(e.target.value)}
            />
            <div>
              {choices.map((r) => (
                <button
                  type="button"
                  key={r.id}
                  className="pref-row"
                  aria-pressed={ids.includes(r.id)}
                  onClick={() => change(toggleId(ids, r.id))}
                >
                  <span className="pref-copy">
                    <strong>{r.name}</strong>
                    <small>{r.description}</small>
                  </span>
                  {ids.includes(r.id) && <CheckIcon />}
                </button>
              ))}
              {!choices.length && <p>No matching {label.toLowerCase()}.</p>}
            </div>
            <footer className="pref-actions">
              <button
                className="quiet"
                type="button"
                onClick={() => {
                  pick(false)
                  create()
                }}
              >
                <PlusIcon />
                Create {kind}
              </button>
              <span className="spacer" />
              <button type="button" className="primary" onClick={() => pick(false)}>
                Done
              </button>
            </footer>
          </div>
        </Sheet>
      )}
    </section>
  )
}
