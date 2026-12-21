import type { WikiGraphResponse } from '../../api'
import type { Doc } from '../../shared/model'
import type { Edge } from './forceLayout'

/** A link target without a note, and the notes that link to it. */
export type Missing = { raw: string; status: string; sources: string[] }
/** The ID of a note is its path. The ID of a missing note is `?` and its name. */
export type GraphNode = { id: string; label: string; degree: number; missing?: Missing }
export type Graph = { nodes: GraphNode[]; edges: Edge[]; missing: number }

/** The path of a relative link, from the root of the space. */
export function targetPath(raw: string, source: string) {
  const parts = source.split('/').slice(0, -1)
  for (const part of raw.split('/')) {
    if (part === '..') parts.pop()
    else if (part && part !== '.') parts.push(part)
  }
  return parts.join('/')
}

/** One node for each note and each missing target, and one line for each linked pair of them. */
export function buildGraph(res: WikiGraphResponse, docs: Doc[]): Graph {
  const files = new Set(docs.map(({ path }) => path))
  const nodes: GraphNode[] = res.notes.map(({ path, title }) => ({
    id: path,
    label: title || path.split('/').pop()!.replace(/\.md$/i, ''),
    degree: 0,
  }))
  const index = new Map(nodes.map(({ id }, i) => [id, i]))
  const edges: Edge[] = []
  const pairs = new Set<string>()
  for (const link of res.links) {
    const from = index.get(link.source_path)
    if (from === undefined) continue
    let id = link.resolved_path
    if (!id) {
      const path = targetPath(link.raw_target, link.source_path)
      if (index.has(path)) id = path
      // A picture, or a file outside the wiki, is there but is no note.
      else if (files.has(path)) continue
    }
    if (!id) {
      const raw = link.raw_target.trim()
      id =
        '?' +
        raw
          .toLowerCase()
          .replace(/^\.\//, '')
          .replace(/^wiki\//, '')
          .replace(/\.md$/, '')
      if (!index.has(id)) {
        index.set(id, nodes.length)
        nodes.push({ id, label: raw, degree: 0, missing: { raw, status: link.status, sources: [] } })
      }
      const { sources } = nodes[index.get(id)!].missing!
      if (!sources.includes(link.source_path)) sources.push(link.source_path)
    }
    const to = index.get(id)
    if (to === undefined || to === from) continue
    const pair = from < to ? `${from} ${to}` : `${to} ${from}`
    if (pairs.has(pair)) continue
    pairs.add(pair)
    edges.push([from, to])
    nodes[from].degree++
    nodes[to].degree++
  }
  return { nodes, edges, missing: nodes.length - res.notes.length }
}

/** The path for the typed name of a new note. */
export function newNotePath(typed: string, docs: Doc[]) {
  const name = typed.trim().replace(/^wiki\//i, '')
  const path = `wiki/${name}${/\.(md|markdown)$/i.test(name) ? '' : '.md'}`
  // A name in other letter case is the same file on a Mac.
  const taken = docs.some((doc) => doc.path.toLowerCase() === path.toLowerCase())
  const valid =
    Boolean(name) && !name.split('/').some((part) => !part.trim() || part === '.' || part === '..')
  return { path, valid: valid && !taken }
}
