import { useEffect, useState } from 'react'
import type { ProviderAccountInfo } from '../../api'
import { Actions, Sheet } from '../../shared/Preferences'
import { codingAgent } from './providers'
import { OauthFields } from './OauthFields'
import { useOauth } from './useOauth'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'
import { FeeField } from './FeeField'

export function CodingAgentEditor({
  provider,
  spaceId,
  accounts,
  remove,
  close,
  refresh,
}: {
  provider: string
  spaceId: string
  accounts: ProviderAccountInfo[]
  remove: (id: string) => Promise<void>
  close: () => void
  refresh: () => Promise<void>
}) {
  const meta = codingAgent(provider)
  const existing = accounts.find((account) => account.provider === provider)
  const [alias, setAlias] = useState(existing?.alias ?? provider)
  const [fee, setFee] = useState(existing ? String(existing.monthly_fee_cents / 100) : '0')
  const [busy, setBusy] = useState(false)
  const oauth = useOauth(provider, alias, fee, spaceId)
  useEffect(() => {
    if (oauth.session?.status === 'succeeded') void refresh().then(close)
  }, [oauth.session?.status, refresh, close])
  return (
    <Sheet title={existing ? `Manage ${meta?.label ?? provider}` : `Set up ${meta?.label ?? provider}`} close={close}>
      <form
        onSubmit={(event) => {
          event.preventDefault()
          void oauth.submit()
        }}
      >
        <Field label="Account name">
          <Input required value={alias} onChange={(event) => setAlias(event.target.value)} />
        </Field>
        <OauthFields {...oauth} connected={!!existing} />
        <FeeField value={fee} change={setFee} />
        {existing && (
          <Button variant="danger" disabled={busy} onClick={() => {
            setBusy(true)
            void remove(existing.id).finally(() => setBusy(false))
          }}>
            Remove account
          </Button>
        )}
        <Actions label={oauth.confirming ? 'Saving…' : 'Save'} disabled={!oauth.canSubmit} cancel={close} />
      </form>
    </Sheet>
  )
}
