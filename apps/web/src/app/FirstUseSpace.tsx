import { useState } from 'react'
import { createOrOpenSpace, mapUnknownError } from '../api'
import { Button } from '../ui/Button'
import { Input } from '../ui/Input'
import { Field } from '../ui/Field'

export function FirstUseSpace({
  onCreated,
}: {
  onCreated: (spaceId: string) => Promise<void>
}) {
  const [rootPath, setRootPath] = useState('')
  const [name, setName] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    if (!rootPath.trim() || busy) return
    setBusy(true)
    setError(null)
    try {
      const detail = await createOrOpenSpace(rootPath.trim(), name.trim() || undefined)
      await onCreated(detail.id)
    } catch (err) {
      setError(mapUnknownError(err).message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <main className="overview">
      <header className="overview-heading">
        <div>
          <div className="overview-eyebrow">FIRST USE</div>
          <h1>Create or open a space</h1>
          <p>Choose a folder on this computer. Polvo keeps the workspace in that directory.</p>
        </div>
      </header>
      <form className="stack" onSubmit={(e) => void submit(e)}>
        <Field label="Folder path">
          <Input
            value={rootPath}
            onChange={(e) => setRootPath(e.target.value)}
            placeholder="/Users/you/spaces/studio"
            aria-label="Space folder path"
            autoFocus
          />
        </Field>
        <Field label="Space name (optional)">
          <Input
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Studio"
            aria-label="Space name"
          />
        </Field>
        {error && (
          <p className="pv-error" role="alert">
            {error}
          </p>
        )}
        <Button type="submit" variant="primary" disabled={!rootPath.trim() || busy}>
          {busy ? 'Opening…' : 'Create or open space'}
        </Button>
      </form>
    </main>
  )
}
