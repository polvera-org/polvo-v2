import { SearchSelect } from '../../shared/SearchSelect'
import type { Service } from './Credentials'
import { LiveSecretField } from './LiveSecretField'

export function LiveServiceAuthFields({
  auth,
  setAuth,
  header,
  setHeader,
  username,
  setUsername,
  secret,
  setSecret,
}: {
  auth: Service['auth']
  setAuth: (auth: Service['auth']) => void
  header: string
  setHeader: (value: string) => void
  username: string
  setUsername: (value: string) => void
  secret: string
  setSecret: (value: string) => void
}) {
  return (
    <>
      <div className="pref-stack">
        <strong>Authentication</strong>
        <SearchSelect
          label="Authentication"
          value={auth}
          options={(['Bearer token', 'API key header', 'Basic authentication'] as const).map((value) => ({
            value,
            label: value,
          }))}
          change={setAuth}
        />
      </div>
      {auth === 'API key header' && (
        <label>
          Header name
          <input required value={header} onChange={(event) => setHeader(event.target.value)} />
        </label>
      )}
      {auth === 'Basic authentication' && (
        <label>
          Username
          <input required value={username} onChange={(event) => setUsername(event.target.value)} />
        </label>
      )}
      <LiveSecretField
        label={auth === 'Basic authentication' ? 'Password' : 'Secret'}
        value={secret}
        onChange={setSecret}
        hint="Write-only. Paste the secret again to save changes."
      />
    </>
  )
}
