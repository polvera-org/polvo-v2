import { requestJson } from './client'
import type { WikiGraphResponse, WikiRenameApplyResponse, WikiRenamePreviewResponse, WikiSearchSetup } from './wikiTypes'

/** Every note of the wiki and every link between them. */
export async function getWikiGraph(spaceId: string): Promise<WikiGraphResponse> {
  return requestJson<WikiGraphResponse>(`/api/v1/spaces/${encodeURIComponent(spaceId)}/wiki/graph`, {
    method: 'GET',
  })
}

export async function previewWikiRename(
  spaceId: string,
  from: string,
  to: string,
): Promise<WikiRenamePreviewResponse> {
  const qs = `?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}`
  return requestJson<WikiRenamePreviewResponse>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/wiki/rename-preview${qs}`,
    { method: 'GET' },
  )
}

export async function applyWikiRename(
  spaceId: string,
  from: string,
  to: string,
): Promise<WikiRenameApplyResponse> {
  return requestJson<WikiRenameApplyResponse>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/wiki/rename`,
    { method: 'POST', body: JSON.stringify({ from, to }) },
  )
}

export async function getWikiSearchSetup(): Promise<WikiSearchSetup> {
  return requestJson<WikiSearchSetup>('/api/v1/wiki-search', { method: 'GET' })
}

export async function installWikiSearch(): Promise<WikiSearchSetup> {
  return requestJson<WikiSearchSetup>('/api/v1/wiki-search/install', { method: 'POST' })
}
