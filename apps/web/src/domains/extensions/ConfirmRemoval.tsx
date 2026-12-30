import { useState, type ReactNode } from 'react'
import { Sheet } from '../../shared/Preferences'
import { Button } from '../../ui/Button'

/**
 * Asks before something is removed, and says why it could not be. `children` say what goes with it. A removal
 * that runs cannot be taken back, so the question stays until it ends.
 */
export function ConfirmRemoval({
  title,
  action,
  children,
  remove,
  close,
}: {
  title: string
  /** What the button that removes says. */
  action: string
  children: ReactNode
  remove: () => Promise<void>
  close: () => void
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  return (
    <Sheet title={title} close={busy ? undefined : close}>
      <div className="stack">
        <p>{children}</p>
        {error && <p role="alert">{error}</p>}
        <footer className="pref-actions">
          <Button variant="quiet" disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button
            variant="danger"
            // Not `disabled`, which would take the focus away.
            aria-disabled={busy || undefined}
            onClick={() => {
              if (busy) return
              setBusy(true)
              setError('')
              remove().then(close, (err: unknown) => {
                setError(err instanceof Error ? err.message : 'Polvo did not answer.')
                setBusy(false)
              })
            }}
          >
            {busy ? 'Removing…' : action}
          </Button>
        </footer>
      </div>
    </Sheet>
  )
}
