import { expect, it } from 'vitest'
import { entryName, nearestFolder, treeEntries } from './filesTreeRender'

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

it('finds the nearest folder that still has files', () => {
  const paths = ['wiki/product/vision.md', 'projects/app/a.ts']
  expect(nearestFolder(paths, 'wiki/product')).toBe('wiki/product')
  expect(nearestFolder(paths, 'wiki/product/old/older')).toBe('wiki/product')
  // A name that is only the start of another is not that folder.
  expect(nearestFolder(paths, 'wiki/pro')).toBe('wiki')
  expect(nearestFolder(paths, 'skills/gone')).toBe('')
  expect(nearestFolder([], 'wiki/product')).toBe('')
})

it('names folders in plain words', () => {
  expect(entryName('projects')).toBe('Projects')
  expect(entryName('projects/app/.worktrees')).toBe('Parallel tasks')
  expect(entryName('wiki/agents')).toBe('agents')
})
