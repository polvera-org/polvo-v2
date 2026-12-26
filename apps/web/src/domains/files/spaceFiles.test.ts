import { beforeEach, describe, expect, it, vi } from 'vitest'
import { listSpaceFiles, readSpaceFile } from '../../api'
import { keepLoadedDocs, readSpaceDoc, reloadSpaceDocs, withDeletedDrafts } from './spaceFiles'

vi.mock('../../api', () => ({ listSpaceFiles: vi.fn(), readSpaceFile: vi.fn() }))

const note = { path: 'wiki/index.md', text: '# Wiki', revision: 'abc', loaded: true }
const unread = (path: string) => ({ path, text: '', loaded: false })

describe('reloadSpaceDocs', () => {
  beforeEach(() => {
    vi.mocked(listSpaceFiles).mockResolvedValue({
      v: 1,
      space_id: 's',
      entries: ['wiki/index.md', 'wiki/other.md', 'skills/a/SKILL.md'].map((full_path) => ({
        root: full_path.split('/')[0],
        path: full_path.slice(full_path.indexOf('/') + 1),
        full_path,
      })),
    })
    vi.mocked(readSpaceFile).mockImplementation(async (_space, root, path) => ({
      v: 1,
      space_id: 's',
      root,
      path,
      revision: 'new',
      text: `${path} now`,
      size_bytes: 1,
      is_binary: false,
    }))
  })

  it('reads open files and skills again, and no others', async () => {
    expect(await reloadSpaceDocs('s', () => [note])).toEqual([
      { path: 'wiki/index.md', text: 'index.md now', revision: 'new', size: 1, loaded: true },
      unread('wiki/other.md'),
      { path: 'skills/a/SKILL.md', text: 'a/SKILL.md now', revision: 'new', size: 1, loaded: true },
    ])
  })

  it('keeps the text of an open file that cannot be read', async () => {
    vi.mocked(readSpaceFile).mockRejectedValue(new Error('offline'))
    const docs = await reloadSpaceDocs('s', () => [note])
    expect(docs[0]).toBe(note)
    expect(docs[2]).toEqual(unread('skills/a/SKILL.md'))
  })
})

it('says when a file is not text', async () => {
  vi.mocked(readSpaceFile).mockResolvedValue({
    v: 1,
    space_id: 's',
    root: 'wiki',
    path: 'logo.png',
    revision: 'abc',
    text: null,
    size_bytes: 9,
    is_binary: true,
  })
  expect(await readSpaceDoc('s', 'wiki/logo.png')).toEqual({
    path: 'wiki/logo.png',
    text: '',
    revision: 'abc',
    size: 9,
    loaded: true,
    binary: true,
  })
})

it('keeps a file that was opened during a reload, and drops a deleted one', () => {
  const gone = { ...note, path: 'wiki/gone.md' }
  expect(keepLoadedDocs([note, gone], [unread('wiki/index.md'), unread('wiki/b.md')])).toEqual([
    note,
    unread('wiki/b.md'),
  ])
})

it('lists a deleted file that has a draft, once the list is known', () => {
  expect(withDeletedDrafts([note], ['wiki/a.md', 'wiki/index.md'])).toEqual([
    { path: 'wiki/a.md', text: '', revision: '', loaded: true },
    note,
  ])
  expect(withDeletedDrafts([], ['wiki/a.md'])).toEqual([])
})
