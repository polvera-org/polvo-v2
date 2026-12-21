import { useEffect, useState } from 'react'
import { GitBranchIcon, MagnifyingGlassIcon } from '@phosphor-icons/react'
import {
  getSpaceHistory,
  searchWiki,
  type GitHistoryResponse,
  type WikiSearchHit,
  type WikiSearchResponse,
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

/** Which search ran, and why it was not qmd. */
function searchNote({ backend, status }: WikiSearchResponse): string {
  if (backend === 'qmd') return 'Searched by meaning.'
  switch (status) {
    case 'not_installed':
      return 'Searched by words. Install semantic search in Settings › Space to search by meaning.'
    case 'installing':
      return 'Searched by words while semantic search installs.'
    case 'starting':
      return 'Searched by words while semantic search starts.'
    case 'failed':
      return 'Searched by words: semantic search failed and starts again in a minute.'
    case 'ready':
      return 'Searched by words: semantic search could not read this query.'
  }
}

export function WikiSearchBox({ spaceId, open }: { spaceId: string; open: Open }) {
  const [query, setQuery] = useState('')
  const [hits, setHits] = useState<WikiSearchHit[]>([])
  const [searching, setSearching] = useState(false)
  const [note, setNote] = useState<string | null>(null)
  const [failed, setFailed] = useState(false)

  useEffect(() => {
    const trimmed = query.trim()
    if (!trimmed) {
      setHits([])
      setNote(null)
      setFailed(false)
      return
    }
    let active = true
    setSearching(true)
    const timer = window.setTimeout(() => {
      void searchWiki(spaceId, trimmed, 6)
        .then((res) => {
          if (!active) return
          setHits(res.hits)
          setNote(searchNote(res))
          setFailed(false)
        })
        .catch(() => {
          if (!active) return
          setHits([])
          setNote(null)
          setFailed(true)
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
      {!searching && failed && (
        <p className="pv-muted">Wiki search is unavailable. You can still open notes from the file tree.</p>
      )}
      {!searching && note && (
        <p className="pv-muted" data-testid="wiki-search-note">
          {hits.length === 0 && 'No matching wiki notes. '}
          {note}
        </p>
      )}
      <WikiSearchHits hits={hits} open={open} />
    </div>
  )
}
