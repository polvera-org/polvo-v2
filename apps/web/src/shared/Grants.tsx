import { useState } from 'react'
import { ArrowUpRightIcon, CheckIcon, PlusIcon, XIcon } from '@phosphor-icons/react'
import { Sheet, toggleId, type Resource } from './Preferences'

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
        <GrantsPickerSheet
          kind={kind}
          label={label}
          query={query}
          search={search}
          choices={choices}
          ids={ids}
          change={change}
          create={create}
          close={() => pick(false)}
        />
      )}
    </section>
  )
}

function GrantsPickerSheet({
  kind,
  label,
  query,
  search,
  choices,
  ids,
  change,
  create,
  close,
}: {
  kind: 'skill' | 'credential'
  label: string
  query: string
  search: (q: string) => void
  choices: Resource[]
  ids: string[]
  change: (ids: string[]) => void
  create: () => void
  close: () => void
}) {
  return (
    <Sheet title={`Add ${kind}`} close={close}>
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
              close()
              create()
            }}
          >
            <PlusIcon />
            Create {kind}
          </button>
          <span className="spacer" />
          <button type="button" className="primary" onClick={close}>
            Done
          </button>
        </footer>
      </div>
    </Sheet>
  )
}