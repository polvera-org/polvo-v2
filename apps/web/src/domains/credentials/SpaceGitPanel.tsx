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
      setStatus(err instanceof Error ? err.message : 'Failed to load Git auth status')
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
      setStatus('Space Git identity connected (scoped to this space only).')
      await refresh()
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to save Space Git PAT')
    }
  }

  async function onDisconnect() {
    try {
      await deleteSpaceGitAuth(spaceId)
      setStatus('Space Git identity disconnected and broker helper revoked.')
      await refresh()
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to disconnect Space Git auth')
    }
  }

  return (
    <section className="stack pref-group" data-testid="space-git-panel">
      {status && <p role="status">{status}</p>}
      <GitSyncStatus history={history} />
      {info?.connected ? (
        <p>
          Connected to <strong>{info.provider_host}</strong> as <code>{info.username}</code>.{' '}
          <Button onClick={() => void onDisconnect()}>
            Disconnect
          </Button>
        </p>
      ) : (
        <p>Not connected. Local commits and history still work offline without a PAT.</p>
      )}
      <form onSubmit={(e) => void onConnect(e)}>
        <Field label="Git host">
          <Input value={host} onChange={(e) => setHost(e.target.value)} required />
        </Field>
        <Field label="Username">
          <Input value={username} onChange={(e) => setUsername(e.target.value)} />
        </Field>
        <Field label="Personal Access Token (write-only)">
          <Input
            type="password"
            autoComplete="new-password"
            value={token}
            onChange={(e) => setToken(e.target.value)}
            placeholder="Paste fine-grained PAT"
            required
          />
        </Field>
        <Button variant="primary" type="submit">
          {info?.connected ? 'Update Space Git PAT' : 'Connect Space Git PAT'}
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
      {history.dirty_count > 0 ? ` · ${history.dirty_count} modified` : ''}
    </p>
  )
}
