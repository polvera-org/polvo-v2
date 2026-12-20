import { useState } from 'react'
import { updateSpace } from '../../api'
import { Switch } from '../../ui/Switch'

export function SpaceNetwork({
  spaceId,
  network,
  onChanged,
}: {
  spaceId: string
  network: boolean
  onChanged: () => Promise<void>
}) {
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  async function change(network: boolean) {
    setBusy(true)
    setError(null)
    try {
      await updateSpace(spaceId, { network })
      await onChanged()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not change the network')
    } finally {
      setBusy(false)
    }
  }

  return (
    <section className="stack pref-group">
      <div className="pref-heading">
        <strong id="space-network">Network</strong>
        <Switch
          aria-labelledby="space-network"
          aria-describedby="space-network-hint"
          checked={network}
          disabled={busy}
          change={(next) => void change(next)}
        />
      </div>
      <p id="space-network-hint">
        Lets the agents of this space reach the internet from their sandbox; Claude Code and Antigravity need it to
        work.
      </p>
      {error && <p role="alert">{error}</p>}
    </section>
  )
}
