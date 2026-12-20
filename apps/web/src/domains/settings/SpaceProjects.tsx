import { useState } from 'react'
import { attachProject, detachProject, type ProjectBindingInfo } from '../../api'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

export function SpaceProjects({
  spaceId,
  projects,
  onChanged,
}: {
  spaceId: string
  projects: ProjectBindingInfo[]
  onChanged: () => Promise<void>
}) {
  const [path, setPath] = useState('')
  const [alias, setAlias] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  async function attach(e: React.FormEvent) {
    e.preventDefault()
    if (!path.trim() || busy) return
    setBusy(true)
    setError(null)
    try {
      await attachProject(spaceId, path.trim(), alias.trim() || undefined)
      setPath('')
      setAlias('')
      await onChanged()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not attach project')
    } finally {
      setBusy(false)
    }
  }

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
      <strong>Projects</strong>
      <p>Attach a local folder. Detaching removes the binding and leaves the files in place.</p>
      {projects.length === 0 ? (
        <p>No projects attached yet.</p>
      ) : (
        <ul>
          {projects.map((p) => (
            <li key={p.id}>
              <span>
                {p.alias}
                {p.missing_hint ? ` · ${p.missing_hint}` : ''}
              </span>{' '}
              <Button variant="quiet" disabled={busy} onClick={() => void detach(p.id)}>
                Detach
              </Button>
            </li>
          ))}
        </ul>
      )}
      <form onSubmit={(e) => void attach(e)}>
        <Field label="Local path">
          <Input
            value={path}
            onChange={(e) => setPath(e.target.value)}
            placeholder="/Users/you/projects/app"
            aria-label="Project local path"
          />
        </Field>
        <Field label="Alias (optional)">
          <Input
            value={alias}
            onChange={(e) => setAlias(e.target.value)}
            placeholder="app"
            aria-label="Project alias"
          />
        </Field>
        {error && (
          <p role="alert">{error}</p>
        )}
        <Button type="submit" variant="primary" disabled={!path.trim() || busy}>
          Attach project
        </Button>
      </form>
    </section>
  )
}
