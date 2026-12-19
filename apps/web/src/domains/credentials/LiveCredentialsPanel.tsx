import { useCallback, useEffect, useState } from 'react'
import {
  deleteProviderAccount,
  deleteServiceCredential,
  listProviderAccounts,
  listServiceCredentials,
  upsertProviderAccount,
  upsertServiceCredential,
  type ProviderAccountInfo,
  type ServiceCredentialInfo,
} from '../../api'

const PROVIDERS = ['subq', 'openrouter', 'opencode_go', 'openai', 'anthropic'] as const

export function LiveCredentialsPanel({ spaceId }: { spaceId: string }) {
  const [accounts, setAccounts] = useState<ProviderAccountInfo[]>([])
  const [services, setServices] = useState<ServiceCredentialInfo[]>([])
  const [status, setStatus] = useState<string | null>(null)

  const [provider, setProvider] = useState<string>('subq')
  const [acctAlias, setAcctAlias] = useState('')
  const [acctSecret, setAcctSecret] = useState('')
  const [monthlyFee, setMonthlyFee] = useState('0')

  const [svcAlias, setSvcAlias] = useState('')
  const [svcOrigin, setSvcOrigin] = useState('https://')
  const [svcScheme, setSvcScheme] = useState<'bearer' | 'api_key_header' | 'basic'>('bearer')
  const [svcHeader, setSvcHeader] = useState('Authorization')
  const [svcSecret, setSvcSecret] = useState('')

  const refresh = useCallback(async () => {
    try {
      const [acctRes, svcRes] = await Promise.all([
        listProviderAccounts(),
        listServiceCredentials(spaceId),
      ])
      setAccounts(acctRes.accounts)
      setServices(svcRes.credentials)
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to load credentials')
    }
  }, [spaceId])

  useEffect(() => {
    void refresh()
  }, [refresh])

  async function onSaveProvider(e: React.FormEvent) {
    e.preventDefault()
    if (!acctAlias.trim() || !acctSecret.trim()) return
    setStatus(null)
    try {
      await upsertProviderAccount({
        provider,
        alias: acctAlias.trim(),
        secret: acctSecret.trim(),
        billing_space_id: spaceId,
        monthly_fee_cents: Math.round((Number(monthlyFee) || 0) * 100),
      })
      setAcctAlias('')
      setAcctSecret('')
      setStatus('Provider account saved to encrypted local storage.')
      await refresh()
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to save provider account')
    }
  }

  async function onDeleteProvider(id: string) {
    try {
      await deleteProviderAccount(id)
      setStatus('Provider account removed.')
      await refresh()
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to remove provider account')
    }
  }

  async function onSaveService(e: React.FormEvent) {
    e.preventDefault()
    if (!svcAlias.trim() || !svcOrigin.trim() || !svcSecret.trim()) return
    setStatus(null)
    try {
      await upsertServiceCredential(spaceId, {
        alias: svcAlias.trim(),
        upstream_origin: svcOrigin.trim(),
        scheme: svcScheme,
        header_name: svcHeader.trim() || undefined,
        secret: svcSecret.trim(),
      })
      setSvcAlias('')
      setSvcSecret('')
      setStatus('Service credential saved (broker-proxied; secret never enters sandbox).')
      await refresh()
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to save service credential')
    }
  }

  async function onDeleteService(id: string) {
    try {
      await deleteServiceCredential(spaceId, id)
      setStatus('Service credential deleted and active broker handles revoked immediately.')
      await refresh()
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to delete service credential')
    }
  }

  return (
    <section className="pref-group" data-testid="live-credentials-panel">
      <strong>Live Encrypted Credentials</strong>
      <p>Secrets are encrypted at rest on the host and never returned to the browser.</p>
      {status && <p role="status">{status}</p>}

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
            {PROVIDERS.map((p) => (
              <option key={p} value={p}>
                {p}
              </option>
            ))}
          </select>
        </label>
        <label>
          Account alias
          <input
            value={acctAlias}
            onChange={(e) => setAcctAlias(e.target.value)}
            placeholder="main-subq"
            required
          />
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
          <input
            type="number"
            min="0"
            step="1"
            value={monthlyFee}
            onChange={(e) => setMonthlyFee(e.target.value)}
          />
        </label>
        <button className="primary" type="submit">
          Save provider account
        </button>
      </form>

      <h3>Space Service Credentials (Broker-Proxied)</h3>
      {services.length > 0 && (
        <ul>
          {services.map((s) => (
            <li key={s.id} data-testid={`service-credential-${s.alias}`}>
              <strong>{s.alias}</strong> → {s.upstream_origin} ({s.scheme}){' '}
              <button type="button" onClick={() => void onDeleteService(s.id)}>
                Revoke &amp; delete
              </button>
            </li>
          ))}
        </ul>
      )}
      <form onSubmit={(e) => void onSaveService(e)}>
        <label>
          Alias
          <input
            value={svcAlias}
            onChange={(e) => setSvcAlias(e.target.value)}
            placeholder="linear"
            required
          />
        </label>
        <label>
          Upstream origin (exact HTTPS)
          <input
            value={svcOrigin}
            onChange={(e) => setSvcOrigin(e.target.value)}
            placeholder="https://api.linear.app"
            required
          />
        </label>
        <label>
          Auth scheme
          <select
            value={svcScheme}
            onChange={(e) => setSvcScheme(e.target.value as 'bearer' | 'api_key_header' | 'basic')}
          >
            <option value="bearer">Bearer token</option>
            <option value="api_key_header">API key header</option>
            <option value="basic">Basic auth</option>
          </select>
        </label>
        {svcScheme === 'api_key_header' && (
          <label>
            Header name
            <input value={svcHeader} onChange={(e) => setSvcHeader(e.target.value)} />
          </label>
        )}
        <label>
          Secret (write-only)
          <input
            type="password"
            autoComplete="new-password"
            value={svcSecret}
            onChange={(e) => setSvcSecret(e.target.value)}
            placeholder="Paste service secret"
            required
          />
        </label>
        <button className="primary" type="submit">
          Save service credential
        </button>
      </form>
    </section>
  )
}
