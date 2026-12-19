import { useState } from 'react'
import { Sheet, Actions, AgentAccess } from '../../shared/Preferences'
import { originFor } from './credentialsOrigin'
import type { Service } from './Credentials'
import type { ServiceEditorProps } from './ServiceEditor.types'
import { ServiceEditorRemove } from './ServiceEditorRemove'
import { ServiceEditorAuthFields } from './ServiceEditorAuthFields'

export function ServiceEditorForm({ initial, agents, assignTo, save, remove, close }: ServiceEditorProps) {
  const [draft, setDraft] = useState<Service>(
    initial ?? {
      id: crypto.randomUUID(),
      name: '',
      origin: '',
      auth: 'Bearer token',
      header: 'X-API-Key',
      username: '',
    },
  )
  const [ids, setIds] = useState(
    assignTo ? [assignTo] : agents.filter((a) => a.credentials?.includes(draft.id)).map((a) => a.id),
  )
  const [replace, setReplace] = useState(false),
    [deleting, del] = useState(false)
  const patch = (p: Partial<Service>) => setDraft({ ...draft, ...p })
  const origin = originFor(draft.origin)
  const needsSecret =
    !initial ||
    replace ||
    origin !== initial.origin ||
    draft.auth !== initial.auth ||
    draft.header !== initial.header ||
    draft.username !== initial.username
  return (
    <Sheet title={initial ? 'Manage credential' : 'Add credential'} close={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (!origin || !draft.name.trim()) return
          save({ ...draft, name: draft.name.trim(), origin }, ids)
          close()
        }}
      >
        <label>
          Name
          <input required value={draft.name} placeholder="Linear" onChange={(e) => patch({ name: e.target.value })} />
        </label>
        <label>
          Service URL
          <input
            required
            type="url"
            value={draft.origin}
            placeholder="https://api.linear.app"
            onChange={(e) => patch({ origin: e.target.value })}
          />
          <small>HTTPS origin only. No paths, query parameters or embedded secrets.</small>
        </label>
        <ServiceEditorAuthFields
          draft={draft}
          patch={patch}
          needsSecret={needsSecret}
          onReplace={() => setReplace(true)}
        />
        {assignTo ? (
          <p>Save the agent’s changes to grant access.</p>
        ) : (
          <AgentAccess agents={agents} ids={ids} change={setIds} />
        )}
        {initial && remove && (
          <ServiceEditorRemove initial={initial} remove={remove} deleting={deleting} del={del} close={close} />
        )}
        <Actions label="Save credential" cancel={close} disabled={!draft.name.trim() || !origin} />
      </form>
    </Sheet>
  )
}