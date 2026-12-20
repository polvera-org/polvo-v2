export interface WikiSearchHit {
  path: string
  title: string
  heading?: string
  score: number
  snippet: string
}

export interface WikiSearchResponse {
  v: number
  space_id: string
  query: string
  backend: string
  status: string
  hits: WikiSearchHit[]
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
