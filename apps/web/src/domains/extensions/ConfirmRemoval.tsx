import { useState, type ReactNode } from 'react'
import { Sheet } from '../../shared/Preferences'
import { Button } from '../../ui/Button'

/** Asks before something is removed, and says why it could not be. `children` say what goes with it. */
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
    <Sheet title={title} close={close}>
      <div className="stack">
        <p>{children}</p>
        {error && <p role="alert">{error}</p>}
        <footer className="pref-actions">
          <Button variant="quiet" onClick={close}>
            Cancel
          </Button>
          <Button
            variant="danger"
            disabled={busy}
            onClick={() => {
              setBusy(true)
              setError('')
              remove().then(close, (err: unknown) => {
                setError(err instanceof Error ? err.message : 'Polvo did not answer.')
                setBusy(false)
              })
            }}
          >
            {action}
          </Button>
        </footer>
      </div>
    </Sheet>
  )
}
