import type { Doc, Item } from '../shared/model'

const projectOf = (path?: string) => path?.match(/^projects\/[^/]+\//)?.[0]

/** The path for a typed file name. A bare `.plan` name goes to the plans folder of the open project. */
export function newFilePath(typed: string, focus: Item | null, docs: Doc[]) {
  const project =
    projectOf(focus?.kind === 'file' ? focus.id : undefined) ??
    projectOf(docs.find((d) => projectOf(d.path))?.path) ??
    'projects/'
  const path = /^(projects|wiki|tasks|skills)\//.test(typed)
    ? typed
    : /\.plan$/i.test(typed)
      ? `${project}${typed.includes('/') ? '' : 'plans/'}${typed}`
      : `projects/${typed}`
  const valid =
    !path.split('/').some((p) => !p || p === '.' || p === '..') &&
    !docs.some((d) => d.path === path || d.path.startsWith(path + '/') || path.startsWith(d.path + '/'))
  return { path, valid }
}
