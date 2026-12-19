import type { ProviderAccountInfo } from '../../api'
import { LIVE_PROVIDERS } from './liveProviders'

export function LiveProviderGrid({
  accounts,
  open,
}: {
  accounts: ProviderAccountInfo[]
  open: (provider: string) => void
}) {
  return (
    <section className="pref-group">
      <h3>AI Providers</h3>
      <p>Secrets are encrypted at rest on this device and never returned to the browser.</p>
      <div className="provider-grid">
        {LIVE_PROVIDERS.map((provider) => {
          const linked = accounts.filter((account) => account.provider === provider.id)
          const configured = linked.length > 0
          return (
            <button
              key={provider.id}
              type="button"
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
            </button>
          )
        })}
      </div>
    </section>
  )
}
