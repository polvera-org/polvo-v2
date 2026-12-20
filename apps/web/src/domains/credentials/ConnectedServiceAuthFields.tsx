import { SearchSelect } from '../../ui/SearchSelect'
import type { Service } from './serviceMap'
import { SecretField } from './SecretField'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

export function ConnectedServiceAuthFields({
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
      <div className="stack">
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
        <Field label="Header name">
          <Input required value={header} onChange={(event) => setHeader(event.target.value)} />
        </Field>
      )}
      {auth === 'Basic authentication' && (
        <Field label="Username">
          <Input required value={username} onChange={(event) => setUsername(event.target.value)} />
        </Field>
      )}
      <SecretField
        label={auth === 'Basic authentication' ? 'Password' : 'Secret'}
        value={secret}
        onChange={setSecret}
        hint="Write-only. Paste the secret again to save changes."
      />
    </>
  )
}
