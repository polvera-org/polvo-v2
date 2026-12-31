import { useState, type ReactNode } from 'react'
import { Button } from '../ui/Button'
import { Sheet } from './Preferences'

/**
 * Asks before something is done that cannot be taken back, and says why it could not be done. `children` say
 * what goes with it. The question stays until what runs has ended.
 */
export function Confirm({
  title,
  action,
  running,
  variant,
  children,
  run,
  close,
}: {
  title: string
  /** What the button that does it says, and what it says while it does. */
  action: string
  running: string
  variant: 'primary' | 'danger'
  children: ReactNode
  run: () => Promise<unknown>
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
            variant={variant}
            // Not `disabled`, which would take the focus away.
            aria-disabled={busy || undefined}
            onClick={() => {
              if (busy) return
              setBusy(true)
              setError('')
              run().then(close, (err: unknown) => {
                setError(err instanceof Error ? err.message : 'Polvo did not answer.')
                setBusy(false)
              })
            }}
          >
            {busy ? running : action}
          </Button>
        </footer>
      </div>
    </Sheet>
  )
}
