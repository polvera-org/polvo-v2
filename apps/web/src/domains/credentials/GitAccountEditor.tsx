import { useState } from 'react'
import type { SpaceGitAuthInfo } from '../../api'
import { Actions, Sheet } from '../../shared/Preferences'
import { Button } from '../../ui/Button'
import { Field } from '../../ui/Field'
import { Input } from '../../ui/Input'
import { SecretField } from './SecretField'
import type { GitAccountInput } from './useGitAccount'

const GITHUB = 'github.com'
const NEW_GITHUB_TOKEN = 'https://github.com/settings/personal-access-tokens/new'

export function GitAccountEditor({
  account,
  status,
  connect,
  disconnect,
  close,
}: {
  account: SpaceGitAuthInfo | null
  /** What the last save or removal said. */
  status: string | null
  connect: (input: GitAccountInput) => Promise<boolean>
  disconnect: () => Promise<boolean>
  close: () => void
}) {
  const connected = !!account?.connected
  const [host, setHost] = useState(account?.provider_host || GITHUB)
  const [username, setUsername] = useState(account?.username || 'x-access-token')
  const [token, setToken] = useState('')
  const [busy, setBusy] = useState(false)
  const [tried, setTried] = useState(false)
  const github = host.trim() === GITHUB
  const act = (work: () => Promise<boolean>) => {
    setBusy(true)
    setTried(true)
    void work().then((ok) => (ok ? close() : setBusy(false)))
  }
  return (
    <Sheet title="Git account" close={close}>
      <form
        className="stack"
        onSubmit={(event) => {
          event.preventDefault()
          if (!host.trim() || !token.trim() || busy) return
          act(() =>
            connect({
              provider_host: host.trim(),
              username: username.trim() || 'x-access-token',
              token: token.trim(),
            }),
          )
        }}
      >
        <p>The agents of this space can use it with git and gh.</p>
        {connected && (
          <p>
            Connected to <strong>{account?.provider_host}</strong>. A new token replaces the old one.
          </p>
        )}
        <SecretField
          label="Token"
          value={token}
          onChange={setToken}
          hint="You cannot read it here again."
        />
        {github && (
          <small>
            <a className="link" href={NEW_GITHUB_TOKEN} target="_blank" rel="noopener noreferrer">
              Create a token on GitHub
            </a>{' '}
            for the repositories the agents work on, with <strong>Contents</strong> and{' '}
            <strong>Pull requests</strong> set to Read and write.
          </small>
        )}
        <details open={!!account?.provider_host && account.provider_host !== GITHUB}>
          <summary>Use another Git host</summary>
          <div className="stack">
            <Field label="Git host">
              <Input required value={host} placeholder={GITHUB} onChange={(e) => setHost(e.target.value)} />
            </Field>
            <Field label="Username">
              <Input value={username} placeholder="x-access-token" onChange={(e) => setUsername(e.target.value)} />
            </Field>
          </div>
        </details>
        {connected && (
          <div>
            <Button variant="danger" disabled={busy} onClick={() => act(disconnect)}>
              Disconnect
            </Button>
          </div>
        )}
        {tried && status && <p role="status">{status}</p>}
        <Actions
          label={connected ? 'Replace token' : 'Connect'}
          disabled={!host.trim() || !token.trim() || busy}
          cancel={close}
        />
      </form>
    </Sheet>
  )
}
