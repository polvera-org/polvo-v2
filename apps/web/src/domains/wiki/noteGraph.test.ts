import { expect, it } from 'vitest'
import type { WikiGraphResponse } from '../../api'
import { buildGraph, newNotePath } from './noteGraph'

const doc = (path: string) => ({ path, text: '' })

/** A graph answer. A link is `[from, to]`, or `[from, raw, status]` when it leads to no note. */
function answer(notes: string[], links: [string, string, string?][]): WikiGraphResponse {
  return {
    v: 1,
    space_id: 's1',
    notes: notes.map((name) => ({ path: `wiki/${name}.md`, title: name.toUpperCase() })),
    links: links.map(([from, to, status]) => ({
      source_path: `wiki/${from}.md`,
      raw_target: to,
      resolved_path: status ? undefined : `wiki/${to}.md`,
      status: status ?? 'resolved',
      display_text: to,
    })),
  }
}

it('draws one line for each linked pair, and none from a note to itself', () => {
  const graph = buildGraph(answer(['a', 'b', 'c'], [['a', 'b'], ['b', 'a'], ['a', 'b'], ['a', 'a']]), [])
  expect(graph.edges).toEqual([[0, 1]])
  expect(graph.nodes).toEqual([
    { id: 'wiki/a.md', label: 'A', degree: 1 },
    { id: 'wiki/b.md', label: 'B', degree: 1 },
    { id: 'wiki/c.md', label: 'C', degree: 0 },
  ])
  expect(graph.missing).toBe(0)
})

it('gives notes that link to the same missing name one missing node', () => {
  const links: [string, string, string][] = [
    ['a', 'Backups', 'unresolved'],
    ['b', 'wiki/backups.md', 'unresolved'],
    ['b', 'Notes', 'ambiguous'],
  ]
  const graph = buildGraph(answer(['a', 'b'], links), [])
  expect(graph.missing).toBe(2)
  expect(graph.nodes.slice(2)).toEqual([
    {
      id: '?backups',
      label: 'Backups',
      degree: 2,
      missing: { raw: 'Backups', status: 'unresolved', sources: ['wiki/a.md', 'wiki/b.md'] },
    },
    { id: '?notes', label: 'Notes', degree: 1, missing: { raw: 'Notes', status: 'ambiguous', sources: ['wiki/b.md'] } },
  ])
})

it('does not call a file that exists missing', () => {
  const links: [string, string, string][] = [
    ['deep/a', '../b.md', 'unresolved'],
    ['deep/a', 'plan.png', 'unresolved'],
    ['b', '../projects/app/README.md', 'unresolved'],
  ]
  const docs = [doc('wiki/deep/plan.png'), doc('projects/app/README.md')]
  const graph = buildGraph(answer(['deep/a', 'b'], links), docs)
  expect(graph.missing).toBe(0)
  expect(graph.edges).toEqual([[0, 1]])
})

it('makes the path of a new note from its name', () => {
  const docs = [doc('wiki/product/Vision.md')]
  expect(newNotePath(' Pricing ', docs)).toEqual({ path: 'wiki/Pricing.md', valid: true })
  expect(newNotePath('wiki/product/Pricing.md', docs)).toEqual({ path: 'wiki/product/Pricing.md', valid: true })
  expect(newNotePath('Release 1.2', docs).path).toBe('wiki/Release 1.2.md')
  for (const typed of ['', 'product/', '../secret', 'product//a', 'product/vision']) {
    expect(newNotePath(typed, docs).valid, typed).toBe(false)
  }
})
