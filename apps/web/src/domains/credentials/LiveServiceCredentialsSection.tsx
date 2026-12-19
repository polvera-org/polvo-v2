import type { ServiceCredentialInfo } from '../../api'

export function LiveServiceCredentialsSection({
  services,
  svcAlias,
  setSvcAlias,
  svcOrigin,
  setSvcOrigin,
  svcScheme,
  setSvcScheme,
  svcHeader,
  setSvcHeader,
  svcSecret,
  setSvcSecret,
  onSaveService,
  onDeleteService,
}: {
  services: ServiceCredentialInfo[]
  svcAlias: string
  setSvcAlias: (v: string) => void
  svcOrigin: string
  setSvcOrigin: (v: string) => void
  svcScheme: 'bearer' | 'api_key_header' | 'basic'
  setSvcScheme: (v: 'bearer' | 'api_key_header' | 'basic') => void
  svcHeader: string
  setSvcHeader: (v: string) => void
  svcSecret: string
  setSvcSecret: (v: string) => void
  onSaveService: (e: React.FormEvent) => void
  onDeleteService: (id: string) => void
}) {
  return (
    <>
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
          <input value={svcAlias} onChange={(e) => setSvcAlias(e.target.value)} placeholder="linear" required />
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
    </>
  )
}