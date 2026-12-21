import { useState } from 'react'
import { attachProject, type SpaceDetailResponse } from '../../api'
import { Actions, Sheet } from '../../shared/Preferences'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'
import { FolderField } from '../files/FolderField'

/** The sheet that attaches a folder of this computer. `added` gets the space as it is with the new project. */
export function AddProject({
  spaceId,
  close,
  added,
}: {
  spaceId: string
  close: () => void
  added: (space: SpaceDetailResponse) => Promise<void>
}) {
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
      await added(await attachProject(spaceId, path, alias.trim() || undefined))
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
