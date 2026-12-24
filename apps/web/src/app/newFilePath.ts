import type { Doc } from '../shared/model'

/** The path for a typed file name. */
export function newFilePath(typed: string, docs: Doc[]) {
  const path = /^(projects|wiki|tasks|workflows|skills)\//.test(typed) ? typed : `projects/${typed}`
  const valid =
    !path.split('/').some((p) => !p || p === '.' || p === '..') &&
    !docs.some((d) => d.path === path || d.path.startsWith(path + '/') || path.startsWith(d.path + '/'))
  return { path, valid }
}
