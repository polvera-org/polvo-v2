const ROOTS = new Set(['wiki', 'tasks', 'workflows', 'skills', 'agents', 'projects'])

export type ApiFileRef = { root: string; path: string }

export function uiPathToApi(uiPath: string): ApiFileRef | null {
  const trimmed = uiPath.replace(/^\/+/, '').replace(/\\/g, '/')
  const slash = trimmed.indexOf('/')
  if (slash <= 0) return null
  const root = trimmed.slice(0, slash)
  const path = trimmed.slice(slash + 1)
  if (!ROOTS.has(root) || !path || path.split('/').some((p) => !p || p === '.' || p === '..')) {
    return null
  }
  return { root, path }
}

export function apiToUiPath(root: string, path: string): string {
  const rel = path.replace(/^\/+/, '')
  return rel ? `${root}/${rel}` : root
}

export function fileEntryUiPath(entry: { root: string; path: string; full_path?: string }): string {
  if (entry.full_path) return entry.full_path.replace(/\\/g, '/')
  return apiToUiPath(entry.root, entry.path)
}
