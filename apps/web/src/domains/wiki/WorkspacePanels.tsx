import { useEffect, useState } from 'react'
import { GitBranchIcon } from '@phosphor-icons/react'
import { getProjectHistory, getSpaceHistory, type GitHistoryResponse } from '../../api'
import './wiki.css'

/** The last commits of the space, or of one of its projects. */
export function HistoryBody({ spaceId, projectId }: { spaceId: string; projectId?: string }) {
  const [history, setHistory] = useState<GitHistoryResponse | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    let active = true
    setError(null)
    setHistory(null)
    void (projectId ? getProjectHistory(spaceId, projectId) : getSpaceHistory(spaceId))
      .then((res) => {
        if (active) setHistory(res)
      })
      .catch((err) => {
        if (active) setError(err instanceof Error ? err.message : 'History unavailable')
      })
    return () => {
      active = false
    }
  }, [spaceId, projectId])

  if (error) {
    return (
      <div className="history" data-testid="history">
        <p className="pv-muted">{error}</p>
      </div>
    )
  }
  if (!history) {
    return (
      <div className="history" data-testid="history">
        <p className="pv-muted">Loading history…</p>
      </div>
    )
  }
  return (
    <div className="history" data-testid="history">
      <b>
        <GitBranchIcon />
        {history.branch}
        {history.dirty_count ? ` · ${history.dirty_count} modified` : ''}
      </b>
      {history.status_hint && <p className="pv-muted">{history.status_hint}</p>}
      {history.commits.length === 0 ? (
        <p className="pv-muted">No commits recorded yet.</p>
      ) : (
        history.commits.slice(0, 6).map((c) => (
          <p key={c.sha} title={`${c.short_sha} · ${c.author}`}>
            {c.summary} · <span>{c.short_sha}</span>
          </p>
        ))
      )}
    </div>
  )
}
