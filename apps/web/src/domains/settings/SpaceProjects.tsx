import { useState } from 'react'
import { FolderIcon, PlusIcon } from '@phosphor-icons/react'
import { removeProject, type ProjectBindingInfo } from '../../api'
import { Button } from '../../ui/Button'
import { AddProject } from '../projects/AddProject'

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

  async function remove(id: string) {
    setBusy(true)
    setError(null)
    try {
      await removeProject(spaceId, id)
      await onChanged()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not remove the project')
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
      <p>Add a folder for your agents to work in. Removing a project leaves its folder and files in place.</p>
      {projects.map((p) => (
        <div key={p.id} className="pref-row">
          <FolderIcon size={20} />
          <span className="pref-copy">
            <strong>{p.alias}</strong>
            <small>{p.missing_hint ?? <code>{p.path}</code>}</small>
          </span>
          <Button variant="quiet" disabled={busy} onClick={() => void remove(p.id)}>
            Remove
          </Button>
        </div>
      ))}
      {!projects.length && <div className="pref-empty">No projects yet</div>}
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
