import { useState } from 'react'
import type { ProviderAccountInfo } from '../../api'
import { Actions, Sheet } from '../../shared/Preferences'
import { providerById } from './providers'
import { SecretField } from './SecretField'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'
import { FeeField, useAccountChange } from './FeeField'
import { ModelsField } from './ModelsField'

export function ProviderEditor({
  provider,
  accounts,
  save,
  remove,
  close,
  refresh,
}: {
  provider: string
  accounts: ProviderAccountInfo[]
  save: (input: { provider: string; alias: string; secret: string; monthlyFee: string }) => Promise<void>
  remove: (id: string) => Promise<void>
  close: () => void
  refresh: () => Promise<void>
}) {
  const meta = providerById(provider)
  const existing = accounts.find((account) => account.provider === provider)
  const [alias, setAlias] = useState(existing?.alias ?? provider)
  const [secret, setSecret] = useState('')
  const [fee, setFee] = useState(existing ? String(existing.monthly_fee_cents / 100) : '0')
  const [models, setModels] = useState(existing?.models)
  const [busy, setBusy] = useState(false)
  const change = useAccountChange(existing, fee, models)
  // A new name is a new account, which needs its key.
  const needsSecret = !existing || alias.trim() !== existing.alias
  const title = existing ? `Manage ${meta?.label ?? provider}` : `Set up ${meta?.label ?? provider}`
  return (
    <Sheet title={title} close={close}>
      <form
        onSubmit={(event) => {
          event.preventDefault()
          if (!alias.trim() || busy) return
          if (!secret.trim()) {
            if (needsSecret || !change.changed) return
            setBusy(true)
            return void change.save().then(refresh).then(close, () => setBusy(false))
          }
          setBusy(true)
          const saved = existing && !needsSecret && change.changed ? change.save() : Promise.resolve()
          void saved.then(() => save({ provider, alias, secret, monthlyFee: fee })).finally(() => setBusy(false))
        }}
      >
        <Field label="Account name">
          <Input required value={alias} onChange={(event) => setAlias(event.target.value)} />
        </Field>
        <SecretField
          label={meta?.secretLabel ?? 'API key'}
          value={secret}
          onChange={setSecret}
          required={needsSecret}
          hint={
            provider === 'chatgpt_siwc'
              ? 'Paste the local token file path. The file contents stay on this device.'
              : 'Write-only. The key is encrypted on this device and never shown again.'
          }
        />
        <FeeField value={fee} change={setFee} />
        {existing && models && <ModelsField account={existing} models={models} change={setModels} />}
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
        <Actions
          label={existing ? 'Save changes' : 'Connect'}
          disabled={busy || (!!existing && !needsSecret && !secret.trim() && !change.changed)}
          cancel={close}
        />
      </form>
    </Sheet>
  )
}
