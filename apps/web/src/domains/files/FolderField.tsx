import { useEffect, useState } from 'react'
import { ArrowUpIcon, FolderIcon } from '@phosphor-icons/react'
import { listFolders, mapUnknownError, type FolderListResponse } from '../../api'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import './folder-field.css'

/** A folder on the computer Polvo runs on, typed or chosen by browsing. */
export function FolderField({
  label,
  value,
  change,
}: {
  label: string
  value: string
  change: (path: string) => void
}) {
  const [browsing, setBrowsing] = useState(false)
  return (
    <div className="field">
      <span>{label}</span>
      {browsing ? (
        <FolderPicker
          start={value}
          label={label}
          choose={(path) => {
            change(path)
            setBrowsing(false)
          }}
          cancel={() => setBrowsing(false)}
        />
      ) : (
        <div className="folder-field">
          <Input
            aria-label={label}
            value={value}
            onChange={(event) => change(event.target.value)}
            placeholder="Type a path, or choose a folder"
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
          />
          <Button variant="quiet" aria-label={`Choose ${label.toLowerCase()}`} onClick={() => setBrowsing(true)}>
            Choose…
          </Button>
        </div>
      )}
    </div>
  )
}

function FolderPicker({
  start,
  label,
  choose,
  cancel,
}: {
  start: string
  label: string
  choose: (path: string) => void
  cancel: () => void
}) {
  const [at, setAt] = useState(start)
  const [listing, setListing] = useState<FolderListResponse | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    let live = true
    listFolders(at || undefined).then(
      (res) => {
        if (!live) return
        setListing(res)
        setError(null)
      },
      (err) => {
        if (live) setError(mapUnknownError(err).message)
      },
    )
    return () => {
      live = false
    }
  }, [at])

  return (
    <div className="folder-picker" role="group" aria-label={`Browse for ${label.toLowerCase()}`}>
      <div className="folder-picker-path">
        <Button
          variant="quiet"
          aria-label="Parent folder"
          title="Parent folder"
          disabled={!listing?.parent}
          onClick={() => listing?.parent && setAt(listing.parent)}
        >
          <ArrowUpIcon />
        </Button>
        <code>{listing?.path ?? at}</code>
      </div>
      {listing && at && listing.path !== at && (
        <p className="folder-picker-note">
          <code>{at}</code> does not exist yet, so this is the nearest folder. Cancel to keep it; Polvo makes it.
        </p>
      )}
      <div className="folder-picker-list">
        {error && <p role="alert">{error}</p>}
        {listing?.folders.map((folder) => (
          <Button key={folder.path} onClick={() => setAt(folder.path)}>
            <FolderIcon aria-hidden="true" />
            {folder.name}
          </Button>
        ))}
        {listing && !listing.folders.length && <p>No folders inside.</p>}
      </div>
      <div className="folder-picker-actions">
        <Button variant="primary" disabled={!listing} onClick={() => listing && choose(listing.path)}>
          Use this folder
        </Button>
        <Button variant="quiet" onClick={cancel}>
          Cancel
        </Button>
      </div>
    </div>
  )
}
