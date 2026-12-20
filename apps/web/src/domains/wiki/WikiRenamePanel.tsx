import { useState } from 'react'
import { applyWikiRename, previewWikiRename, type WikiRenamePatch } from '../../api'
import type { Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Field } from '../../ui/Field'
import { Input } from '../../ui/Input'

export function WikiRenamePanel({
  spaceId,
  docPath,
  open,
}: {
  spaceId: string
  docPath: string
  open: Open
}) {
  const from = docPath.startsWith('wiki/') ? docPath.slice('wiki/'.length) : docPath
  const [to, setTo] = useState(from)
  const [patches, setPatches] = useState<WikiRenamePatch[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const preview = async () => {
    setBusy(true)
    setError(null)
    try {
      const res = await previewWikiRename(spaceId, from, to)
      setPatches(res.patches)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Rename preview failed')
    } finally {
      setBusy(false)
    }
  }

  const apply = async () => {
    setBusy(true)
    setError(null)
    try {
      await applyWikiRename(spaceId, from, to)
      open({ kind: 'file', id: `wiki/${to.replace(/^wiki\//, '')}` })
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Rename failed')
    } finally {
      setBusy(false)
    }
  }

  return (
    <details className="pv-wiki-links" data-testid="wiki-rename">
      <summary>Rename note</summary>
      <Field label="New path">
        <Input value={to} onChange={(e) => setTo(e.target.value)} />
      </Field>
      <div className="pref-actions">
        <Button disabled={busy || !to.trim() || to === from} onClick={() => void preview()}>
          Preview references
        </Button>
        <Button disabled={busy || !to.trim() || to === from} onClick={() => void apply()}>
          Apply rename
        </Button>
      </div>
      {error && <p className="pref-warning">{error}</p>}
      {patches && (
        <ul>
          {patches.length === 0 ? (
            <li>No other notes need updates.</li>
          ) : (
            patches.map((patch) => <li key={patch.path}>{patch.path}</li>)
          )}
        </ul>
      )}
    </details>
  )
}
