import { useEffect, useState } from 'react'
import { getSpaceHistory, type GitHistoryResponse } from '../../api'
import { useGitAccount } from '../credentials/useGitAccount'
import { Button } from '../../ui/Button'

/** Whether the space is in sync with its remote, and a way to its Git account in Credentials. */
export function SpaceGit({ spaceId, openAccount }: { spaceId: string; openAccount: () => void }) {
  const { account, summary } = useGitAccount(spaceId)
  const [history, setHistory] = useState<GitHistoryResponse | null>(null)
  useEffect(() => {
    getSpaceHistory(spaceId).then(setHistory, () => setHistory(null))
  }, [spaceId])
  return (
    <section className="stack" data-testid="space-git-panel">
      <GitSyncStatus history={history} />
      <div className="pref-row">
        <span className="pref-copy">
          <strong>Git account</strong>
          <small>
            {summary}
            {account && !account.connected && '. Commits and history on this computer work without an account.'}
          </small>
        </span>
        <Button variant="link" disabled={!account} onClick={openAccount}>
          {account?.connected ? 'Manage' : 'Connect'}
        </Button>
      </div>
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
