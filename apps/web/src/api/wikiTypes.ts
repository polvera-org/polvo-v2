export interface WikiSearchHit {
  path: string
  title: string
  heading?: string
  score: number
  snippet: string
}

/** Which search answered: qmd finds notes by meaning, full-text search by their words. */
export type WikiSearchBackend = 'qmd' | 'sqlite_fts'

/** The state of qmd, the semantic wiki search, for this Polvo or for one space. */
export type WikiSearchState = 'not_installed' | 'installing' | 'starting' | 'ready' | 'failed'

export interface WikiSearchResponse {
  v: number
  space_id: string
  query: string
  backend: WikiSearchBackend
  /** The state of qmd in the space. `ready` with `sqlite_fts` means qmd refused this query. */
  status: WikiSearchState
  hits: WikiSearchHit[]
}

export interface WikiSearchSetup {
  v: number
  state: WikiSearchState
  step?: string
  error?: string
  download_bytes: number
  disk_bytes: number
}

export interface WikiLinkItem {
  source_path: string
  raw_target: string
  resolved_path?: string
  status: string
  display_text: string
  heading?: string
}

export interface WikiLinksResponse {
  v: number
  space_id: string
  path: string
  outgoing: WikiLinkItem[]
  backlinks: WikiLinkItem[]
  unresolved: WikiLinkItem[]
  related: string[]
}

export interface WikiGraphResponse {
  v: number
  space_id: string
  notes: { path: string; title: string }[]
  links: WikiLinkItem[]
}

export interface WikiRenamePatch {
  path: string
  expected_revision: string
  updated_text: string
}

export interface WikiRenamePreviewResponse {
  v: number
  space_id: string
  from: string
  to: string
  patches: WikiRenamePatch[]
}

export interface WikiRenameApplyResponse {
  v: number
  space_id: string
  paths: string[]
}
