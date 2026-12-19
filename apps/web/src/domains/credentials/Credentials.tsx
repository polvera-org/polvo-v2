import { useContext, useState } from 'react'
import { SearchSelect } from '../../shared/SearchSelect'
import {
  OpenAiLogoIcon,
  GoogleLogoIcon,
  KeyIcon,
  PlusIcon,
  StarFourIcon,
  CaretRightIcon,
  PlugsConnectedIcon,
} from '@phosphor-icons/react'
import {
  ModelContext,
  apiProviders,
  logins,
  subscription,
  harness,
  type Account,
  type Provider,
} from '../credentials/Models'
import { Sheet, Actions, AgentAccess, Faces } from '../../shared/Preferences'
import type { Agent } from '../../shared/model'

export type Service = {
  id: string
  name: string
  origin: string
  auth: 'Bearer token' | 'API key header' | 'Basic authentication'
  header: string
  username: string
}
export const demoServices: Service[] = [
  {
    id: 'linear',
    name: 'Linear',
    origin: 'https://api.linear.app',
    auth: 'Bearer token',
    header: '',
    username: '',
  },
]
export type Connections = {
  current: string
  setAccounts: (a: Account[]) => void
  services: Service[]
  saveService: (s: Service, ids: string[]) => void
  removeService: (s: Service) => void
  agents: Agent[]
}
const loginIcons = { ChatGPT: OpenAiLogoIcon, Claude: StarFourIcon, Google: GoogleLogoIcon }
// Deliberately discarded. Real enrollment sends a write-only value to Rust;
// account and service records returned to the UI contain references, never secrets.
function MockSecret({ label }: { label: string }) {
  // Deliberately no name, state or persisted value, not even a key suffix.
  return (
    <label>
      {label}
      <input
        aria-label={label}
        type="password"
        autoComplete="new-password"
        required
        placeholder="Enter a placeholder only"
      />
      <small>Simulation only. Don’t enter a real secret. This value is discarded.</small>
    </label>
  )
}
function AccountEditor({
  initial,
  login,
  current,
  close,
  setAccounts,
}: {
  initial?: Account
  login?: Provider
  current: string
  close: () => void
  setAccounts: Connections['setAccounts']
}) {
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
          <details open={!!initial}>
            <summary>Subscription cost</summary>
            <div className="pref-stack">
              <div className="form-row">
                <label>
                  Monthly fee (USD)
                  <input
                    type="number"
                    min="0"
                    max="9999"
                    step="0.01"
                    value={fee}
                    onChange={(e) => setFee(+e.target.value)}
                  />
                </label>
                <label>
                  Billing day
                  <input
                    type="number"
                    required
                    min="1"
                    max="31"
                    value={day}
                    onChange={(e) => setDay(+e.target.value)}
                  />
                </label>
              </div>
              <p>Counted once in Overview for the space that added this account.</p>
            </div>
          </details>
        ) : !initial || replace ? (
          <MockSecret label="API key" />
        ) : (
          <button type="button" className="quiet" onClick={() => setReplace(true)}>
            Replace API key
          </button>
        )}
        {initial && (
          <>
            <div className="pref-actions">
              <button type="button" className="danger" onClick={() => disconnect(true)}>
                Disconnect
              </button>
              <button type="button" className="quiet" onClick={() => test(true)}>
                Test connection
              </button>
            </div>
            {tested && <p role="status">Simulated connection successful.</p>}
            {remove && (
              <div className="pref-stack">
                <p>
                  Disconnect from all spaces? Agents using this account will need a new model connection.
                </p>
                <button
                  type="button"
                  className="danger"
                  onClick={() => {
                    setAccounts(accounts.filter((a) => a.id !== initial.id))
                    close()
                  }}
                >
                  Disconnect from all spaces
                </button>
              </div>
            )}
          </>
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
function originFor(raw: string) {
  try {
    const u = new URL(raw)
    if (
      u.protocol === 'https:' &&
      u.pathname === '/' &&
      !u.search &&
      !u.hash &&
      !u.username &&
      !u.password
    )
      return u.origin
  } catch {}
  return ''
}
export function ServiceEditor({
  initial,
  agents,
  assignTo,
  save,
  remove,
  close,
}: {
  initial?: Service
  agents: Agent[]
  assignTo?: string
  save: Connections['saveService']
  remove?: Connections['removeService']
  close: () => void
}) {
  const [draft, setDraft] = useState<Service>(
    initial ?? {
      id: crypto.randomUUID(),
      name: '',
      origin: '',
      auth: 'Bearer token',
      header: 'X-API-Key',
      username: '',
    },
  )
  const [ids, setIds] = useState(
    assignTo ? [assignTo] : agents.filter((a) => a.credentials?.includes(draft.id)).map((a) => a.id),
  )
  const [replace, setReplace] = useState(false),
    [deleting, del] = useState(false)
  const patch = (p: Partial<Service>) => setDraft({ ...draft, ...p })
  const origin = originFor(draft.origin)
  const needsSecret =
    !initial ||
    replace ||
    origin !== initial.origin ||
    draft.auth !== initial.auth ||
    draft.header !== initial.header ||
    draft.username !== initial.username
  return (
    <Sheet title={initial ? 'Manage credential' : 'Add credential'} close={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (!origin || !draft.name.trim()) return
          save({ ...draft, name: draft.name.trim(), origin }, ids)
          close()
        }}
      >
        <label>
          Name
          <input
            required
            value={draft.name}
            placeholder="Linear"
            onChange={(e) => patch({ name: e.target.value })}
          />
        </label>
        <label>
          Service URL
          <input
            required
            type="url"
            value={draft.origin}
            placeholder="https://api.linear.app"
            onChange={(e) => patch({ origin: e.target.value })}
          />
          <small>HTTPS origin only. No paths, query parameters or embedded secrets.</small>
        </label>
        <div className="pref-stack">
          <strong>Authentication</strong>
          <SearchSelect
            label="Authentication"
            value={draft.auth}
            options={(['Bearer token', 'API key header', 'Basic authentication'] as const).map(
              (value) => ({ value, label: value }),
            )}
            change={(auth) => patch({ auth })}
          />
        </div>
        {draft.auth === 'API key header' && (
          <label>
            Header name
            <input
              required
              pattern="[A-Za-z0-9\-]+"
              value={draft.header}
              onChange={(e) => patch({ header: e.target.value })}
            />
          </label>
        )}
        {draft.auth === 'Basic authentication' && (
          <label>
            Username
            <input
              required
              value={draft.username}
              onChange={(e) => patch({ username: e.target.value })}
            />
          </label>
        )}
        {needsSecret ? (
          <MockSecret label={draft.auth === 'Basic authentication' ? 'Password' : 'Secret'} />
        ) : (
          <button className="quiet" type="button" onClick={() => setReplace(true)}>
            Replace secret
          </button>
        )}
        {assignTo ? (
          <p>Save the agent’s changes to grant access.</p>
        ) : (
          <AgentAccess agents={agents} ids={ids} change={setIds} />
        )}
        {initial && remove && (
          <button
            className="danger"
            type="button"
            onClick={() => {
              if (!deleting) del(true)
              else {
                remove(initial)
                close()
              }
            }}
          >
            {deleting ? 'Confirm removal from all agents' : 'Remove credential'}
          </button>
        )}
        <Actions label="Save credential" cancel={close} disabled={!draft.name.trim() || !origin} />
      </form>
    </Sheet>
  )
}
export function Credentials({
  agents,
  services,
  saveService,
  removeService,
  current,
  setAccounts,
}: Connections) {
  const { accounts } = useContext(ModelContext)
  const [editing, edit] = useState<{ account?: Account; login?: Provider }>(),
    [service, pick] = useState<Service | null>()
  const close = () => edit(undefined)
  const row = (a: Account) => (
    <button key={a.id} className="pref-row account-row" onClick={() => edit({ account: a })}>
      <span className="pref-copy">
        <strong>{a.name}</strong>
        <small>
          {a.provider} · {subscription(a.provider) ? harness(a.provider) : 'API key'}
        </small>
      </span>
      <span className="connection-ok">Connected</span>
      <CaretRightIcon />
    </button>
  )
  return (
    <>
      <section className="pref-group">
        <h3>AI Providers</h3>
        <p>Models are available across spaces on this device. All connections here are simulated.</p>
        {logins.map((provider) => {
          const Icon = loginIcons[provider]
          const linked = accounts.filter((a) => a.provider === provider)
          return (
            <div className="provider-block" key={provider}>
              <div className="pref-row">
                <Icon size={23} />
                <span className="pref-copy">
                  <strong>{provider}</strong>
                  <small>
                    {provider === 'ChatGPT' ? 'ChatGPT Subscription · Crab' : harness(provider)}
                  </small>
                </span>
                <button
                  className="quiet"
                  aria-label={`Log in with ${provider}`}
                  onClick={() => edit({ login: provider })}
                >
                  {linked.length ? 'Add another account' : `Log in with ${provider}`}
                </button>
              </div>
              {linked.map(row)}
            </div>
          )
        })}
        <div className="api-divider">
          <span>or</span>
          <button className="pref-link" onClick={() => edit({})}>
            <PlusIcon />
            Add API key
          </button>
        </div>
        {accounts.filter((a) => !subscription(a.provider)).map(row)}
      </section>
      <section className="pref-group">
        <div className="pref-heading">
          <h3>Service credentials</h3>
          <button className="quiet" onClick={() => pick(null)}>
            <PlusIcon />
            Add credential
          </button>
        </div>
        <p>
          Only assigned agents in this space can use a service through the proxy. Git access is
          configured separately in Space.
        </p>
        {services.map((s) => (
          <button key={s.id} className="pref-row" onClick={() => pick(s)}>
            <KeyIcon size={20} />
            <span className="pref-copy">
              <strong>{s.name}</strong>
              <small>{s.origin}</small>
            </span>
            <Faces agents={agents.filter((a) => a.credentials?.includes(s.id))} />
            <CaretRightIcon />
          </button>
        ))}
        {!services.length && (
          <div className="pref-empty">
            <PlugsConnectedIcon size={22} />
            No services connected
          </div>
        )}
      </section>
      {editing && (
        <AccountEditor
          initial={editing.account}
          login={editing.login}
          current={current}
          setAccounts={setAccounts}
          close={close}
        />
      )}
      {service !== undefined && (
        <ServiceEditor
          initial={service ?? undefined}
          agents={agents}
          save={saveService}
          remove={removeService}
          close={() => pick(undefined)}
        />
      )}
    </>
  )
}
