import { useState } from 'react'
import { ArrowUpRightIcon, CheckIcon, PlusIcon, XIcon } from '@phosphor-icons/react'
import { Sheet, toggleId, type Resource } from './Preferences'
import { Button } from '../ui/Button'
import { Input } from '../ui/Input'

const labels = { skill: 'Skills', project: 'Projects', credential: 'Credentials' }
type Kind = keyof typeof labels

export function Grants({
  kind,
  items,
  ids,
  change,
  create,
  inspect,
}: {
  inspect?: (id: string) => void
  kind: Kind
  items: Resource[]
  ids: string[]
  change: (ids: string[]) => void
  /** Makes one that the space does not have yet. Projects are attached in the settings of the space. */
  create: () => void
}) {
  const [picking, pick] = useState(false),
    [query, search] = useState('')
  const choices = items.filter((i) =>
    `${i.name} ${i.description}`.toLowerCase().includes(query.toLowerCase()),
  )
  const label = labels[kind]
  return (
    <section className="stack pref-group">
      <div className="pref-heading">
        <h3>{label}</h3>
        <Button
          variant="quiet"
          onClick={() => {
            search('')
            pick(true)
          }}
        >
          <PlusIcon />
          Add {kind}
        </Button>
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
              <Button
                variant="tool"
                title={`Open ${r.name}`}
                aria-label={`Open ${r.name}`}
                onClick={() => inspect(id)}
              >
                <ArrowUpRightIcon />
              </Button>
            )}
            <Button
              variant="tool"
              aria-label={`Remove ${r?.name ?? id}`}
              onClick={() => change(toggleId(ids, id))}
            >
              <XIcon />
            </Button>
          </div>
        )
      })}
      {kind === 'project' && (
        <p>This agent can read and change everything in its projects. A change here counts from its next turn.</p>
      )}
      {kind === 'credential' && (
        <p>
          This agent gets each assigned credential as an environment variable, and can use it without
          asking.
        </p>
      )}
      {picking && (
        <GrantsPickerSheet
          kind={kind}
          label={label}
          query={query}
          search={search}
          choices={choices}
          none={!items.length}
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
  none,
  ids,
  change,
  create,
  close,
}: {
  kind: Kind
  label: string
  query: string
  search: (q: string) => void
  choices: Resource[]
  /** The space has none to choose from. */
  none: boolean
  ids: string[]
  change: (ids: string[]) => void
  create: () => void
  close: () => void
}) {
  return (
    <Sheet title={`Add ${kind}`} close={close}>
      <div className="stack">
        <Input
          aria-label={`Search ${label.toLowerCase()}`}
          placeholder={`Search ${label.toLowerCase()}…`}
          value={query}
          onChange={(e) => search(e.target.value)}
        />
        <div>
          {choices.map((r) => (
            <Button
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
            </Button>
          ))}
          {!choices.length && (
            <p>{none ? `This space has no ${label.toLowerCase()} yet.` : `No matching ${label.toLowerCase()}.`}</p>
          )}
        </div>
        <footer className="pref-actions">
          <Button
            variant="quiet"
            onClick={() => {
              close()
              create()
            }}
          >
            {kind === 'project' ? (
              'Manage projects'
            ) : (
              <>
                <PlusIcon />
                Create {kind}
              </>
            )}
          </Button>
          <span className="spacer" />
          <Button variant="primary" onClick={close}>
            Done
          </Button>
        </footer>
      </div>
    </Sheet>
  )
}