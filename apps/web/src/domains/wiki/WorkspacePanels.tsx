import { useEffect, useState } from 'react'
import { GitBranchIcon, MagnifyingGlassIcon } from '@phosphor-icons/react'
import {
  getSpaceHistory,
  searchWiki,
  type GitHistoryResponse,
  type WikiSearchHit,
} from '../../api'
import type { Open } from '../../shared/model'
import { WikiSearchHits, focusFirstWikiHit } from './WikiSearchHits'
import './wiki.css'
import { Input } from '../../ui/Input'

export function HistoryBody({ spaceId }: { spaceId: string }) {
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
        {history.dirty_count > 0 ? ` · ${history.dirty_count} modified` : ''}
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

export function WikiSearchBox({ spaceId, open }: { spaceId: string; open: Open }) {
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
        <Input
          bare
          type="search"
          aria-label="Search wiki"
          placeholder="Search wiki…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown') {
              e.preventDefault()
              focusFirstWikiHit(e.currentTarget.closest('.pv-wiki-search'))
            }
          }}
        />
      </div>
      {searching && <p className="pv-muted">Searching…</p>}
      {!searching && status === 'unavailable' && (
        <p className="pv-muted">Wiki search is unavailable. You can still open notes from the file tree.</p>
      )}
      {!searching && status && status !== 'ready' && status !== 'unavailable' && (
        <p className="pv-muted">Wiki index is {status}. Title and path matches still work.</p>
      )}
      {!searching && backend && hits.length > 0 && (
        <p className="pv-muted">Search via {backend === 'qmd' ? 'qmd' : 'full-text index'}</p>
      )}
      {!searching && query.trim() && hits.length === 0 && status !== 'unavailable' && (
        <p className="pv-muted">No matching wiki notes.</p>
      )}
      <WikiSearchHits hits={hits} open={open} />
    </div>
  )
}
