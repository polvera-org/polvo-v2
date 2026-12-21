import { expect, it } from 'vitest'
import { treeEntries } from './filesTreeRender'

it('lists folders before files, each by name', () => {
  const paths = ['wiki/10-later.md', 'wiki/2-next.md', 'wiki/about.md', 'wiki/product/vision.md', 'wiki/Market/a.md']
  expect(treeEntries(paths, 'wiki/')).toEqual([
    { name: 'Market', folder: true },
    { name: 'product', folder: true },
    { name: '2-next.md', folder: false },
    { name: '10-later.md', folder: false },
    { name: 'about.md', folder: false },
  ])
})
