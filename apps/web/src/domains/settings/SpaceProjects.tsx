import { useState } from 'react'
import { FolderIcon, PlusIcon } from '@phosphor-icons/react'
import { attachProject, detachProject, type ProjectBindingInfo } from '../../api'
import { Actions, Sheet } from '../../shared/Preferences'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'
import { FolderField } from '../files/FolderField'

/** The projects of a space, and the one way to attach one: Add project. */
export function SpaceProjects({
  spaceId,
  projects,
  onChanged,
}: {
  spaceId: string
  projects: ProjectBindingInfo[]
  onChanged: () => Promise<void>
}) {
  const [adding, setAdding] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  async function detach(id: string) {
    setBusy(true)
    setError(null)
    try {
      await detachProject(spaceId, id)
      await onChanged()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not detach project')
    } finally {
      setBusy(false)
    }
  }

  return (
    <section className="stack pref-group">
      <div className="pref-heading">
        <h3>Projects</h3>
        <Button variant="quiet" onClick={() => setAdding(true)}>
          <PlusIcon />
          Add project
        </Button>
      </div>
      <p>Attach a folder on this computer. Detaching removes the binding and leaves the files in place.</p>
      {projects.map((p) => (
        <div key={p.id} className="pref-row">
          <FolderIcon size={20} />
          <span className="pref-copy">
            <strong>{p.alias}</strong>
            <small>{p.missing_hint ?? <code>{p.path}</code>}</small>
          </span>
          <Button variant="quiet" disabled={busy} onClick={() => void detach(p.id)}>
            Detach
          </Button>
        </div>
      ))}
      {!projects.length && <div className="pref-empty">No projects attached yet</div>}
      {error && <p role="alert">{error}</p>}
      {adding && (
        <AddProject
          spaceId={spaceId}
          close={() => setAdding(false)}
          added={async () => {
            setAdding(false)
            await onChanged()
          }}
        />
      )}
    </section>
  )
}

function AddProject({ spaceId, close, added }: { spaceId: string; close: () => void; added: () => Promise<void> }) {
  const [path, setPath] = useState('')
  const [alias, setAlias] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  async function add(e: React.FormEvent) {
    e.preventDefault()
    if (!path.trim() || busy) return
    setBusy(true)
    setError(null)
    try {
      await attachProject(spaceId, path, alias.trim() || undefined)
      await added()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not attach project')
      setBusy(false)
    }
  }

  return (
    <Sheet title="Add project" close={close}>
      <form onSubmit={(e) => void add(e)}>
        <FolderField label="Project folder" value={path} change={setPath} />
        <p>Polvo creates the folder if it does not exist yet.</p>
        <Field label="Alias (optional)">
          <Input value={alias} onChange={(e) => setAlias(e.target.value)} placeholder="app" aria-label="Project alias" />
        </Field>
        {error && <p role="alert">{error}</p>}
        <Actions label={busy ? 'Adding…' : 'Add'} disabled={!path.trim() || busy} cancel={close} />
      </form>
    </Sheet>
  )
}
