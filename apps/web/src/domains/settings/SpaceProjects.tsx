import { useState } from 'react'
import { FolderIcon, PlusIcon } from '@phosphor-icons/react'
import { detachProject, type ProjectBindingInfo } from '../../api'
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
