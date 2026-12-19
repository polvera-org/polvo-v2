import { useState } from 'react'
import type { ProviderAccountInfo } from '../../api'
import { Actions, Sheet } from '../../shared/Preferences'
import { liveProvider } from './liveProviders'
import { LiveSecretField } from './LiveSecretField'

export function LiveProviderEditor({
  provider,
  accounts,
  save,
  remove,
  close,
}: {
  provider: string
  accounts: ProviderAccountInfo[]
  save: (input: { provider: string; alias: string; secret: string; monthlyFee: string }) => Promise<void>
  remove: (id: string) => Promise<void>
  close: () => void
}) {
  const meta = liveProvider(provider)
  const existing = accounts.find((account) => account.provider === provider)
  const [alias, setAlias] = useState(existing?.alias ?? provider)
  const [secret, setSecret] = useState('')
  const [fee, setFee] = useState(existing ? String(existing.monthly_fee_cents / 100) : '0')
  const [busy, setBusy] = useState(false)
  const title = existing ? `Manage ${meta?.label ?? provider}` : `Set up ${meta?.label ?? provider}`
  return (
    <Sheet title={title} close={close}>
      <form
        onSubmit={(event) => {
          event.preventDefault()
          if (!alias.trim() || !secret.trim() || busy) return
          setBusy(true)
          void save({ provider, alias, secret, monthlyFee: fee }).finally(() => setBusy(false))
        }}
      >
        <label>
          Account name
          <input required value={alias} onChange={(event) => setAlias(event.target.value)} />
        </label>
        <LiveSecretField
          label={meta?.secretLabel ?? 'API key'}
          value={secret}
          onChange={setSecret}
          hint={
            provider === 'chatgpt_siwc'
              ? 'Paste the local token file path. The file contents stay on this device.'
              : 'Write-only. The key is encrypted on this device and never shown again.'
          }
        />
        <label>
          Monthly fee (USD)
          <input type="number" min="0" step="0.01" value={fee} onChange={(event) => setFee(event.target.value)} />
        </label>
        {existing && (
          <button
            className="danger"
            type="button"
            disabled={busy}
            onClick={() => {
              setBusy(true)
              void remove(existing.id).finally(() => setBusy(false))
            }}
          >
            Remove account
          </button>
        )}
        <Actions label={existing ? 'Save changes' : 'Connect'} disabled={busy} cancel={close} />
      </form>
    </Sheet>
  )
}
