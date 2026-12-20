import { useState } from 'react'
import type { ProviderAccountInfo } from '../../api'
import { Actions, Sheet } from '../../shared/Preferences'
import { providerById } from './providers'
import { SecretField } from './SecretField'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

export function ProviderEditor({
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
  const meta = providerById(provider)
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
        <Field label="Account name">
          <Input required value={alias} onChange={(event) => setAlias(event.target.value)} />
        </Field>
        <SecretField
          label={meta?.secretLabel ?? 'API key'}
          value={secret}
          onChange={setSecret}
          hint={
            provider === 'chatgpt_siwc'
              ? 'Paste the local token file path. The file contents stay on this device.'
              : 'Write-only. The key is encrypted on this device and never shown again.'
          }
        />
        <Field label="Monthly fee (USD)">
          <Input type="number" min="0" step="0.01" value={fee} onChange={(event) => setFee(event.target.value)} />
        </Field>
        {existing && (
          <Button
            variant="danger"
            disabled={busy}
            onClick={() => {
              setBusy(true)
              void remove(existing.id).finally(() => setBusy(false))
            }}
          >
            Remove account
          </Button>
        )}
        <Actions label={existing ? 'Save changes' : 'Connect'} disabled={busy} cancel={close} />
      </form>
    </Sheet>
  )
}
