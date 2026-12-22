import { useEffect, useState } from 'react'
import type { ProviderAccountInfo } from '../../api'
import { Actions, Sheet } from '../../shared/Preferences'
import { chatgptAccounts } from './providers'
import { OauthFields } from './OauthFields'
import { SecretField } from './SecretField'
import { useOauth } from './useOauth'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'
import { SearchSelect } from '../../ui/SearchSelect'
import { FeeField, useAccountChange } from './FeeField'
import { ModelsField } from './ModelsField'

export function ChatgptEditor({
  spaceId,
  accounts,
  save,
  remove,
  close,
  refresh,
}: {
  spaceId: string
  accounts: ProviderAccountInfo[]
  save: (input: { provider: string; alias: string; secret: string; monthlyFee: string }) => Promise<void>
  remove: (id: string) => Promise<void>
  close: () => void
  refresh: () => Promise<void>
}) {
  const linked = chatgptAccounts(accounts)
  const existing = linked.find((account) => account.provider === 'chatgpt_siwc') ?? linked[0]
  const [method, setMethod] = useState(existing?.provider === 'openai' ? 'api_key' : 'account')
  const [alias, setAlias] = useState(existing?.alias ?? 'chatgpt')
  const [secret, setSecret] = useState('')
  const [fee, setFee] = useState(existing ? String(existing.monthly_fee_cents / 100) : '0')
  const [busy, setBusy] = useState(false)
  const oauth = useOauth('chatgpt_siwc', alias, fee, spaceId)
  // The connected account of the chosen method, whose fee and models Save changes.
  const current = linked.find((account) => account.provider === (method === 'api_key' ? 'openai' : 'chatgpt_siwc'))
  const [models, setModels] = useState<string[]>()
  const shown = models ?? current?.models
  const change = useAccountChange(current, fee, shown)
  const saveChange = change.changed && !oauth.pending
  const keepKey = method === 'api_key' && !!current && alias.trim() === current.alias && !secret.trim()
  useEffect(() => {
    if (oauth.session?.status === 'succeeded') void refresh().then(close)
  }, [oauth.session?.status, refresh, close])
  return (
    <Sheet title={existing ? 'Manage ChatGPT' : 'Set up ChatGPT'} close={close}>
      <form
        onSubmit={(event) => {
          event.preventDefault()
          if (method !== 'api_key') {
            if (oauth.canSubmit) return void oauth.submit()
            if (!saveChange || busy) return
            setBusy(true)
            return void change.save().then(refresh).then(close, () => setBusy(false))
          }
          if (keepKey) {
            if (!change.changed || busy) return
            setBusy(true)
            return void change.save().then(refresh).then(close, () => setBusy(false))
          }
          if (!alias.trim() || !secret.trim() || busy) return
          setBusy(true)
          const saved = current && alias.trim() === current.alias && change.changed ? change.save() : Promise.resolve()
          void saved.then(() => save({ provider: 'openai', alias, secret, monthlyFee: fee })).finally(() => setBusy(false))
        }}
      >
        <div className="stack">
          <strong>Connection</strong>
          <SearchSelect
            label="Connection"
            value={method}
            options={[
              { value: 'account', label: 'ChatGPT account' },
              { value: 'api_key', label: 'API Key' },
            ]}
            change={(next) => {
              setMethod(next)
              setModels(undefined)
            }}
          />
        </div>
        <Field label="Account name">
          <Input required value={alias} onChange={(event) => setAlias(event.target.value)} />
        </Field>
        {method === 'api_key' ? (
          <SecretField
            label="API key"
            value={secret}
            onChange={setSecret}
            required={!current || alias.trim() !== current.alias}
            hint="Write-only. The key is encrypted on this device and never shown again."
          />
        ) : (
          <>
            <FeeField value={fee} change={setFee} disabled={oauth.pending} />
            <OauthFields {...oauth} connected={existing?.provider === 'chatgpt_siwc'} />
          </>
        )}
        {method === 'api_key' && <FeeField value={fee} change={setFee} />}
        {current && shown && <ModelsField account={current} models={shown} change={setModels} />}
        {existing && (
          <Button variant="danger" disabled={busy} onClick={() => {
            setBusy(true)
            void remove(existing.id).finally(() => setBusy(false))
          }}>
            Remove account
          </Button>
        )}
        {method === 'api_key' ? (
          <Actions
            label={current ? 'Save changes' : 'Connect'}
            disabled={busy || (keepKey && !change.changed)}
            cancel={close}
          />
        ) : (
          <Actions
            label={oauth.confirming ? 'Saving…' : 'Save'}
            disabled={!(oauth.canSubmit || (saveChange && !busy))}
            cancel={close}
          />
        )}
      </form>
    </Sheet>
  )
}
