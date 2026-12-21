import { useCallback, useEffect, useState } from 'react'
import {
  deleteSpaceGitAuth,
  getSpaceGitAuth,
  getSpaceHistory,
  upsertSpaceGitAuth,
  type GitHistoryResponse,
  type SpaceGitAuthInfo,
} from '../../api'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

export function SpaceGitPanel({ spaceId }: { spaceId: string }) {
  const [info, setInfo] = useState<SpaceGitAuthInfo | null>(null)
  const [host, setHost] = useState('github.com')
  const [username, setUsername] = useState('x-access-token')
  const [token, setToken] = useState('')
  const [status, setStatus] = useState<string | null>(null)
  const [history, setHistory] = useState<GitHistoryResponse | null>(null)

  const refresh = useCallback(async () => {
    try {
      const [res, hist] = await Promise.all([getSpaceGitAuth(spaceId), getSpaceHistory(spaceId)])
      setInfo(res)
      setHistory(hist)
      if (res.provider_host) setHost(res.provider_host)
      if (res.username) setUsername(res.username)
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Could not load the Git account')
    }
  }, [spaceId])

  useEffect(() => {
    void refresh()
  }, [refresh])

  async function onConnect(e: React.FormEvent) {
    e.preventDefault()
    if (!host.trim() || !token.trim()) return
    setStatus(null)
    try {
      await upsertSpaceGitAuth(spaceId, {
        provider_host: host.trim(),
        username: username.trim() || 'x-access-token',
        token: token.trim(),
      })
      setToken('')
      setStatus('Git account saved. The agents of this space get it on their next turn.')
      await refresh()
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Could not save the Git account')
    }
  }

  async function onDisconnect() {
    try {
      await deleteSpaceGitAuth(spaceId)
      setStatus('Git account removed. A running turn keeps the token until it ends.')
      await refresh()
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Could not remove the Git account')
    }
  }

  return (
    <section className="stack" data-testid="space-git-panel">
      {status && <p role="status">{status}</p>}
      <GitSyncStatus history={history} />
      <p>The agents of this space get the token, and can use it with git and gh.</p>
      {info?.connected ? (
        <div className="stack">
          <p>
            Connected to <strong>{info.provider_host}</strong> as <code>{info.username}</code>.
          </p>
          <div>
            <Button variant="quiet" onClick={() => void onDisconnect()}>
              Disconnect
            </Button>
          </div>
        </div>
      ) : (
        <p>Not connected. Commits and history on this computer work without an account.</p>
      )}
      <form className="stack" onSubmit={(e) => void onConnect(e)}>
        <Field label="Git host">
          <Input value={host} onChange={(e) => setHost(e.target.value)} required />
        </Field>
        <Field label="Username">
          <Input value={username} onChange={(e) => setUsername(e.target.value)} />
        </Field>
        <Field label="Personal access token">
          <Input
            type="password"
            autoComplete="new-password"
            value={token}
            onChange={(e) => setToken(e.target.value)}
            placeholder="Paste a token"
            required
          />
          <small>You cannot read it here again.</small>
        </Field>
        <Button variant="primary" type="submit">
          {info?.connected ? 'Update Git account' : 'Connect Git account'}
        </Button>
      </form>
    </section>
  )
}

function GitSyncStatus({ history }: { history: GitHistoryResponse | null }) {
  if (!history) return null
  const sync = history.has_remote
    ? history.ahead || history.behind
      ? `${history.ahead} unpublished, ${history.behind} behind remote`
      : 'In sync with the remote'
    : 'Local only. Commits stay unpublished until a remote is added.'
  return (
    <p data-testid="git-sync-status">
      {sync}
      {history.dirty_count ? ` · ${history.dirty_count} modified` : ''}
    </p>
  )
}
