import type { Agent, Doc, Item } from '../shared/model'

export function spaceAppModalFields({
  clean,
  focus,
  files,
  docs,
  spaces,
  agents,
}: {
  clean: string
  focus: Item | null
  files: Doc[]
  docs: Doc[]
  spaces: { name: string }[]
  agents: Agent[]
}) {
  const projectRoot =
    (focus?.kind === 'file' && focus.id.match(/^projects\/[^/]+\//)?.[0]) ||
    (files.find((f) => /^projects\/[^/]+\//.test(f.path))?.path.match(/^projects\/[^/]+\//)?.[0] ??
      'projects/')
  const path = /^(projects|wiki|skills)\//.test(clean)
    ? clean
    : /\.plan$/i.test(clean)
      ? `${projectRoot}${clean.includes('/') ? '' : 'plans/'}${clean}`
      : `projects/${clean}`
  const duplicateSpace = spaces.some((s) => s.name.toLowerCase() === clean.toLowerCase())
  const validPath =
    !path.split('/').some((p) => !p || p === '.' || p === '..') &&
    !docs.some((d) => d.path === path || d.path.startsWith(path + '/') || path.startsWith(d.path + '/'))
  const hits = [
    ...agents.map((a) => ({ id: a.id, kind: 'chat' as const, label: a.name, agent: a })),
    ...docs.map((d) => ({ id: d.path, kind: 'file' as const, label: d.path, agent: undefined })),
  ].filter((x) => x.label.toLowerCase().includes(clean.toLowerCase()))
  return { path, duplicateSpace, validPath, hits }
}