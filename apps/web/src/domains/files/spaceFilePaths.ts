import type { ProjectBindingInfo } from '../../api'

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

/** What agents see as the folder of the space. */
const guest = '/workspace/'
export type ProjectFolder = Pick<ProjectBindingInfo, 'alias' | 'path'>

/**
 * The path in the space of a whole path that an agent wrote, whether the file is there or not. `null` when it
 * leads out of the space. `agent` wrote it: `/workspace/self` is another folder for each.
 */
export function agentPathToUi(target: string, projects: ProjectFolder[], agent?: string): string | null {
  let path: string | null = null
  if (target.startsWith(guest)) {
    path = target.slice(guest.length)
    // An agent also sees the skills of the space in its own folder.
    if (agent && path.startsWith('self/')) path = path.slice('self/'.length).replace(/^(?!skills\/)/, `agents/${agent}/`)
  } else {
    // A project has the same folder in the sandbox as on this machine.
    const project = projects.find(({ path }) => path && target.startsWith(`${path}/`))
    if (project) path = `projects/${project.alias}${target.slice(project.path!.length)}`
  }
  return path && uiPathToApi(path) ? path : null
}
