import { describe, expect, it } from 'vitest'
import { noteChoices } from './noteChoices'

const docs = (paths: string[]) => paths.map((path) => ({ path, text: '' }))
const notes = [
  'Costs.md',
  'Plan.md',
  'Vision v1.2.md',
  'product/Costs.md',
  'product/Plan B.md',
  'product/Rivals.md',
  'team/Costs.md',
  'team/People.md',
  'team/product/Costs.md',
  'team/product/Rivals.md',
  'archive/vision V1.2.md',
  'wiki/Inner.md',
  'wiki/Plan.md',
]
/**
 * From a note, to a note, and what is written. The test `the_links_that_the_editor_writes_lead_to_their_notes` of
 * the server reads the same lines: change them together.
 */
const written: [from: string, to: string, inner: string | null][] = [
  ['Plan.md', 'Costs.md', 'Costs'],
  ['Plan.md', 'product/Costs.md', 'product/Costs'],
  ['Plan.md', 'product/Plan B.md', 'Plan B'],
  ['Plan.md', 'Vision v1.2.md', 'Vision v1.2'],
  ['Plan.md', 'archive/vision V1.2.md', 'archive/vision V1.2'],
  ['product/Rivals.md', 'product/Costs.md', 'Costs'],
  ['product/Rivals.md', 'Costs.md', null],
  ['product/Rivals.md', 'team/Costs.md', 'team/Costs'],
  ['product/Rivals.md', 'team/product/Rivals.md', 'team/product/Rivals'],
  ['team/People.md', 'product/Plan B.md', 'Plan B'],
  ['team/People.md', 'team/product/Costs.md', 'team/product/Costs'],
  ['team/People.md', 'product/Costs.md', null],
  ['Plan.md', 'wiki/Inner.md', 'Inner'],
  ['Costs.md', 'wiki/Plan.md', null],
]

describe('the notes to link', () => {
  it.each(written)('from %s to %s', (from, to, inner) => {
    const all = noteChoices(docs(notes.map((path) => `wiki/${path}`)), `wiki/${from}`)
    expect(all.find(({ keywords }) => `${keywords}.md` === to)?.value ?? null).toBe(inner)
  })

  it('are those of the wiki, without the note itself and names that a link cannot hold', () => {
    const paths = ['wiki/a.md', 'wiki/b.md', 'wiki/c.markdown', 'wiki/x#1.md', 'wiki/tel:5.md', 'wiki/[y].md', 'wiki/p|q.md', 'wiki/z.png', 'projects/app/r.md']
    expect(noteChoices(docs(paths), 'wiki/a.md')).toEqual([
      { value: 'b', label: 'b', hint: '', keywords: 'b' },
      { value: 'c', label: 'c', hint: '', keywords: 'c' },
    ])
  })

  it('have their path where the name alone would be an address', () => {
    expect(noteChoices(docs(['wiki/a.md', 'wiki/team/tel:5.md']), 'wiki/a.md').map(({ value }) => value)).toEqual(['team/tel:5'])
  })

  it('show the folder', () => {
    expect(noteChoices(docs(['wiki/a.md', 'wiki/product/new/b.md']), 'wiki/a.md')[0]).toMatchObject({ label: 'b', hint: 'product/new' })
  })
})
