import {
  OpenAiLogoIcon,
  GoogleLogoIcon,
  PlusIcon,
  CaretRightIcon,
  StarFourIcon,
} from '@phosphor-icons/react'
import { logins, subscription, harness, type Account, type Provider } from './Models'

const loginIcons = { ChatGPT: OpenAiLogoIcon, Claude: StarFourIcon, Google: GoogleLogoIcon }

export function CredentialsProviders({
  accounts,
  edit,
}: {
  accounts: Account[]
  edit: (v: { account?: Account; login?: Provider } | undefined) => void
}) {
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
  )
}