import type { ProviderAccountInfo } from '../../api'
import { CODING_AGENTS, PROVIDERS, chatgptAccounts } from './providers'
import { Button } from '../../ui/Button'

function ProviderCards({
  items,
  accounts,
  open,
}: {
  items: readonly { id: string; label: string; hint: string }[]
  accounts: ProviderAccountInfo[]
  open: (provider: string) => void
}) {
  return (
    <div className="provider-grid">
      {items.map((provider) => {
        const linked =
          provider.id === 'chatgpt' ? chatgptAccounts(accounts) : accounts.filter((account) => account.provider === provider.id)
        const configured = linked.length > 0
        return (
          <Button
            key={provider.id}
            className="provider-card"
            data-configured={configured}
            data-provider={provider.id}
            onClick={() => open(provider.id)}
          >
            <span className="provider-logo" aria-hidden="true" />
            <strong>{provider.label}</strong>
            <small>{provider.hint}</small>
            <span className={configured ? 'connection-ok' : 'connection-off'}>
              {configured ? 'Configured' : 'Not configured'}
            </span>
            {configured && <small>{linked.map((account) => account.alias).join(', ')}</small>}
          </Button>
        )
      })}
    </div>
  )
}

export function ProviderGrid({
  accounts,
  open,
}: {
  accounts: ProviderAccountInfo[]
  open: (provider: string) => void
}) {
  return (
    <>
      <section className="stack pref-group">
        <h3>AI Providers</h3>
        <p>Secrets are encrypted at rest on this device and never returned to the browser.</p>
        <ProviderCards items={PROVIDERS} accounts={accounts} open={open} />
      </section>
      <section className="stack pref-group">
        <h3>Coding Agents</h3>
        <p>Claude Code and Antigravity sign in with the vendor login. The login stays on this device.</p>
        <ProviderCards items={CODING_AGENTS} accounts={accounts} open={open} />
      </section>
    </>
  )
}
