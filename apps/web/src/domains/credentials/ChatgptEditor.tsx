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
  useEffect(() => {
    if (oauth.session?.status === 'succeeded') void refresh().then(close)
  }, [oauth.session?.status, refresh, close])
  return (
    <Sheet title={existing ? 'Manage ChatGPT' : 'Set up ChatGPT'} close={close}>
      <form
        onSubmit={(event) => {
          event.preventDefault()
          if (method !== 'api_key' || !alias.trim() || !secret.trim() || busy) return
          setBusy(true)
          void save({ provider: 'openai', alias, secret, monthlyFee: fee }).finally(() => setBusy(false))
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
            change={setMethod}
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
            hint="Write-only. The key is encrypted on this device and never shown again."
          />
        ) : (
          <OauthFields {...oauth} connected={existing?.provider === 'chatgpt_siwc'} />
        )}
        <Field label="Monthly fee (USD)">
          <Input type="number" min="0" step="0.01" value={fee} onChange={(event) => setFee(event.target.value)} />
        </Field>
        {existing && (
          <Button variant="danger" disabled={busy} onClick={() => {
            setBusy(true)
            void remove(existing.id).finally(() => setBusy(false))
          }}>
            Remove account
          </Button>
        )}
        {method === 'api_key' ? (
          <Actions label={existing ? 'Save changes' : 'Connect'} disabled={busy} cancel={close} />
        ) : (
          <footer className="pref-actions">
            <Button variant="quiet" onClick={close}>Close</Button>
          </footer>
        )}
      </form>
    </Sheet>
  )
}
