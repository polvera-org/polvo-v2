import { useEffect, useState } from 'react'
import { GitBranchIcon, MagnifyingGlassIcon, WarningCircleIcon } from '@phosphor-icons/react'
import {
  getSpaceHistory,
  searchWiki,
  type GitHistoryResponse,
  type HealthResponse,
  type RevisionConflictResult,
  type WikiSearchHit,
} from '../../api'
import type { Open } from '../../shared/model'

export { WikiBacklinksPanel } from './WikiBacklinksPanel'

export function LiveHistoryBody({ spaceId }: { spaceId: string }) {
  const [history, setHistory] = useState<GitHistoryResponse | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    let active = true
    setError(null)
    void getSpaceHistory(spaceId)
      .then((res) => {
        if (active) setHistory(res)
      })
      .catch((err) => {
        if (active) setError(err instanceof Error ? err.message : 'History unavailable')
      })
    return () => {
      active = false
    }
  }, [spaceId])

  if (error) {
    return (
      <div className="history" data-testid="live-history">
        <p className="pv-live-muted">{error}</p>
      </div>
    )
  }
  if (!history) {
    return (
      <div className="history" data-testid="live-history">
        <p className="pv-live-muted">Loading history…</p>
      </div>
    )
  }
  return (
    <div className="history" data-testid="live-history">
      <b>
        <GitBranchIcon />
        {history.branch}
        {history.dirty_count > 0 ? ` · ${history.dirty_count} modified` : ''}
      </b>
      {history.status_hint && <p className="pv-live-muted">{history.status_hint}</p>}
      {history.commits.length === 0 ? (
        <p className="pv-live-muted">No commits recorded yet.</p>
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

export function LiveWikiSearchBox({ spaceId, open }: { spaceId: string; open: Open }) {
  const [query, setQuery] = useState('')
  const [hits, setHits] = useState<WikiSearchHit[]>([])
  const [searching, setSearching] = useState(false)
  const [status, setStatus] = useState<string | null>(null)
  const [backend, setBackend] = useState<string | null>(null)

  useEffect(() => {
    const trimmed = query.trim()
    if (!trimmed) {
      setHits([])
      setStatus(null)
      setBackend(null)
      return
    }
    let active = true
    setSearching(true)
    const timer = window.setTimeout(() => {
      void searchWiki(spaceId, trimmed, 6)
        .then((res) => {
          if (!active) return
          setHits(res.hits)
          setStatus(res.status)
          setBackend(res.backend)
        })
        .catch(() => {
          if (!active) return
          setHits([])
          setStatus('unavailable')
          setBackend(null)
        })
        .finally(() => {
          if (active) setSearching(false)
        })
    }, 160)
    return () => {
      active = false
      window.clearTimeout(timer)
    }
  }, [spaceId, query])

  return (
    <div className="pv-wiki-search" data-testid="wiki-search-box">
      <div className="pv-wiki-search-input">
        <MagnifyingGlassIcon size={14} />
        <input
          type="search"
          aria-label="Search wiki"
          placeholder="Search wiki…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </div>
      {searching && <p className="pv-live-muted">Searching…</p>}
      {!searching && status === 'unavailable' && (
        <p className="pv-live-muted">Wiki search is unavailable. You can still open notes from the file tree.</p>
      )}
      {!searching && status && status !== 'ready' && status !== 'unavailable' && (
        <p className="pv-live-muted">Wiki index is {status}. Title and path matches still work.</p>
      )}
      {!searching && backend && hits.length > 0 && (
        <p className="pv-live-muted">Search via {backend === 'qmd' ? 'qmd' : 'full-text index'}</p>
      )}
      {!searching && query.trim() && hits.length === 0 && status !== 'unavailable' && (
        <p className="pv-live-muted">No matching wiki notes.</p>
      )}
      {hits.length > 0 && (
        <div className="pv-wiki-search-hits">
          {hits.map((hit) => (
            <button
              key={hit.path}
              type="button"
              className="pv-wiki-hit"
              onClick={(e) => open({ kind: 'file', id: hit.path }, e.shiftKey)}
            >
              <strong>
                {hit.title}
                {hit.heading ? ` › ${hit.heading}` : ''}
              </strong>
              <span>{hit.snippet}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  )
}

export function ConflictBanner({
  conflict,
  onReload,
  onOverwrite,
  onDismiss,
}: {
  conflict: RevisionConflictResult
  onReload: () => void
  onOverwrite: () => void
  onDismiss: () => void
}) {
  return (
    <div className="pv-conflict-banner" role="alert" data-testid="conflict-banner">
      <div className="pv-conflict-msg">
        <WarningCircleIcon size={16} />
        <span>
          <strong>External edit detected.</strong> Your draft was preserved. Reload the latest file or
          overwrite with your draft.
        </span>
      </div>
      <div className="pv-conflict-actions">
        <button type="button" onClick={onReload}>
          Reload latest
        </button>
        <button type="button" className="primary" onClick={onOverwrite}>
          Overwrite with my draft
        </button>
        <button type="button" onClick={onDismiss}>
          Keep editing
        </button>
      </div>
      {conflict.current_text !== undefined && (
        <details className="pv-conflict-compare">
          <summary>Compare latest on disk ({conflict.current_revision.slice(0, 8)})</summary>
          <pre>{conflict.current_text}</pre>
        </details>
      )}
    </div>
  )
}

export function FirstUseRecoveryBar({ health }: { health: HealthResponse | null }) {
  if (!health) return null
  const missing: string[] = []
  if (health.prerequisites.provider_key.status !== 'ok') {
    missing.push(health.prerequisites.provider_key.hint)
  }
  if (health.prerequisites.docker.status !== 'ok') {
    missing.push(health.prerequisites.docker.hint)
  }
  if (health.prerequisites.crabd.status !== 'ok') {
    missing.push(health.prerequisites.crabd.hint)
  }
  if (missing.length === 0) return null
  return (
    <div className="pv-recovery-bar" role="status" data-testid="first-use-recovery">
      <WarningCircleIcon size={15} />
      <span>Setup note: {missing[0]}</span>
    </div>
  )
}
