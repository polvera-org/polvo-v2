import type { ProviderAccountInfo } from '../../api'
import { LIVE_CREDENTIAL_PROVIDERS } from './useLiveCredentials'

export function LiveProviderAccountsSection({
  accounts,
  provider,
  setProvider,
  acctAlias,
  setAcctAlias,
  acctSecret,
  setAcctSecret,
  monthlyFee,
  setMonthlyFee,
  onSaveProvider,
  onDeleteProvider,
}: {
  accounts: ProviderAccountInfo[]
  provider: string
  setProvider: (v: string) => void
  acctAlias: string
  setAcctAlias: (v: string) => void
  acctSecret: string
  setAcctSecret: (v: string) => void
  monthlyFee: string
  setMonthlyFee: (v: string) => void
  onSaveProvider: (e: React.FormEvent) => void
  onDeleteProvider: (id: string) => void
}) {
  return (
    <>
      <h3>AI Provider Accounts</h3>
      {accounts.length > 0 && (
        <ul>
          {accounts.map((a) => (
            <li key={a.id} data-testid={`provider-account-${a.alias}`}>
              <strong>{a.alias}</strong> ({a.provider}) · ${(a.monthly_fee_cents / 100).toFixed(2)}/mo{' '}
              <button type="button" onClick={() => void onDeleteProvider(a.id)}>
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
      <form onSubmit={(e) => void onSaveProvider(e)}>
        <label>
          Provider
          <select value={provider} onChange={(e) => setProvider(e.target.value)}>
            {LIVE_CREDENTIAL_PROVIDERS.map((p) => (
              <option key={p} value={p}>
                {p}
              </option>
            ))}
          </select>
        </label>
        <label>
          Account alias
          <input value={acctAlias} onChange={(e) => setAcctAlias(e.target.value)} placeholder="main-subq" required />
        </label>
        <label>
          API key (write-only)
          <input
            type="password"
            autoComplete="new-password"
            value={acctSecret}
            onChange={(e) => setAcctSecret(e.target.value)}
            placeholder="Paste API key"
            required
          />
        </label>
        <label>
          Monthly subscription fee (USD)
          <input type="number" min="0" step="1" value={monthlyFee} onChange={(e) => setMonthlyFee(e.target.value)} />
        </label>
        <button className="primary" type="submit">
          Save provider account
        </button>
      </form>
    </>
  )
}