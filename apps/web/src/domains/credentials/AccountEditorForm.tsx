import { useContext, useState } from 'react'
import { SearchSelect } from '../../shared/SearchSelect'
import {
  ModelContext,
  apiProviders,
  subscription,
  harness,
  type Account,
  type Provider,
} from './Models'
import { Sheet, Actions } from '../../shared/Preferences'
import { MockSecret } from './credentialsMockSecret'
import type { AccountEditorProps } from './AccountEditor.types'
import { AccountEditorSubscription } from './AccountEditorSubscription'
import { AccountEditorManage } from './AccountEditorManage'

export function AccountEditorForm({ initial, login, current, close, setAccounts }: AccountEditorProps) {
  const { accounts } = useContext(ModelContext)
  const [provider, setProvider] = useState<Provider>(initial?.provider ?? login ?? apiProviders[0])
  const [name, rename] = useState(initial?.name ?? ''),
    [fee, setFee] = useState(initial?.fee ?? 0),
    [day, setDay] = useState(initial?.day ?? 1)
  const [replace, setReplace] = useState(false),
    [tested, test] = useState(false),
    [remove, disconnect] = useState(false)
  const oauth = subscription(provider)
  const label = name.trim() || `Account ${accounts.filter((a) => a.provider === provider).length + 1}`
  const duplicate = accounts.some(
    (a) =>
      a.id !== initial?.id && a.provider === provider && a.name.toLowerCase() === label.toLowerCase(),
  )
  const title = initial ? `Manage ${provider}` : oauth ? `Log in with ${provider}` : 'Add API key'
  return (
    <Sheet title={title} close={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (duplicate) return
          const account = {
            id: initial?.id ?? crypto.randomUUID(),
            name: label,
            provider,
            fee,
            day,
            billingSpace: initial?.billingSpace ?? current,
          }
          setAccounts(
            initial ? accounts.map((a) => (a.id === initial.id ? account : a)) : [...accounts, account],
          )
          close()
        }}
      >
        {oauth ? (
          <p>
            {harness(provider)} · Mock sign-in. No browser login or account access. This connection will
            be available to all spaces on this device.
          </p>
        ) : (
          !initial && (
            <div className="pref-stack">
              <strong>Provider</strong>
              <SearchSelect
                label="Provider"
                value={provider}
                options={apiProviders.map((value) => ({ value, label: value }))}
                change={setProvider}
              />
            </div>
          )
        )}
        <label>
          Account name
          <input value={name} placeholder={label} onChange={(e) => rename(e.target.value)} />
        </label>
        {duplicate && <p role="alert">Choose another name for this account.</p>}
        {oauth ? (
          <AccountEditorSubscription fee={fee} setFee={setFee} day={day} setDay={setDay} open={!!initial} />
        ) : !initial || replace ? (
          <MockSecret label="API key" />
        ) : (
          <button type="button" className="quiet" onClick={() => setReplace(true)}>
            Replace API key
          </button>
        )}
        {initial && (
          <AccountEditorManage
            tested={tested}
            remove={remove}
            disconnect={disconnect}
            test={test}
            initial={initial}
            accounts={accounts}
            setAccounts={setAccounts}
            close={close}
          />
        )}
        <Actions
          label={initial ? 'Save changes' : oauth ? 'Simulate login' : 'Connect'}
          disabled={duplicate}
          cancel={close}
        />
      </form>
    </Sheet>
  )
}
