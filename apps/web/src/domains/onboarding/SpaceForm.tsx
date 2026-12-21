import { useEffect, useState, type FormEvent, type ReactNode } from 'react'
import { createOrOpenSpace, listFolders, mapUnknownError, type SpaceDetailResponse } from '../../api'
import { FolderField } from '../files/FolderField'
import { Button } from '../../ui/Button'
import { Field } from '../../ui/Field'
import { Input } from '../../ui/Input'
import './onboarding.css'

/** Creates a space in a new folder, or in a folder the owner has. Used by the first run and by Add space. */
export function SpaceForm({
  done,
  children,
}: {
  done: (space: SpaceDetailResponse) => Promise<void> | void
  /** Shown at the top of the form, such as a dialog's title. */
  children?: ReactNode
}) {
  const [mode, setMode] = useState<'new' | 'existing'>('new')
  const [name, setName] = useState('My space')
  const [location, setLocation] = useState('')
  const [existing, setExisting] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  // New spaces go in ~/Polvo unless the owner picks another place.
  useEffect(() => {
    listFolders().then(
      (home) => setLocation((current) => current || `${home.path.replace(/\/$/, '')}/Polvo`),
      (err) => setError(mapUnknownError(err).message),
    )
  }, [])

  const folderName = name.trim().replace(/[\\/]+/g, '-')
  const folder = mode === 'new' ? (location.trim() && folderName ? `${location.trim().replace(/\/$/, '')}/${folderName}` : '') : existing.trim()

  async function submit(event: FormEvent) {
    event.preventDefault()
    if (!folder || busy) return
    setBusy(true)
    setError(null)
    try {
      await done(await createOrOpenSpace(folder, mode === 'new' ? name.trim() : undefined))
    } catch (err) {
      setError(mapUnknownError(err).message)
      setBusy(false)
    }
  }

  return (
    <form className="stack" onSubmit={(event) => void submit(event)}>
      {children}
      <div className="choice-pair">
        <Button className="choice" aria-pressed={mode === 'new'} onClick={() => setMode('new')}>
          <strong>New space</strong>
          <small>Start in a new folder.</small>
        </Button>
        <Button className="choice" aria-pressed={mode === 'existing'} onClick={() => setMode('existing')}>
          <strong>Existing folder</strong>
          <small>Open a space, or make a folder you have into one.</small>
        </Button>
      </div>
      {mode === 'new' ? (
        <>
          <Field label="Space name">
            <Input value={name} onChange={(event) => setName(event.target.value)} autoComplete="off" />
          </Field>
          <FolderField label="Location" value={location} change={setLocation} />
          {folder && (
            <p className="welcome-note">
              Polvo keeps the space in <code>{folder}</code>.
            </p>
          )}
        </>
      ) : (
        <>
          <FolderField label="Space folder" value={existing} change={setExisting} />
          <p className="welcome-note">
            If the folder is not a space yet, Polvo adds <code>space.yaml</code>, the folders <code>agents</code>,{' '}
            <code>skills</code>, <code>wiki</code> and <code>projects</code>, and starts Git in it.
          </p>
        </>
      )}
      {error && (
        <p className="pv-error" role="alert">
          {error}
        </p>
      )}
      <Button type="submit" variant="primary" disabled={!folder || busy}>
        {busy ? 'Opening…' : mode === 'new' ? 'Create space' : 'Open space'}
      </Button>
    </form>
  )
}
