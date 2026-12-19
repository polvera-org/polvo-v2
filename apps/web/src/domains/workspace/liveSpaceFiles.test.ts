import { describe, expect, it } from 'vitest'
import { retainLoadedDocs } from './liveSpaceFiles'

describe('retainLoadedDocs', () => {
  it('keeps loaded text when the listed revision is unchanged', () => {
    const listed = [{ path: 'wiki/index.md', text: '', revision: 'abc', loaded: false }]
    const previous = [{ path: 'wiki/index.md', text: '# Wiki', revision: 'abc', loaded: true }]
    expect(retainLoadedDocs(previous, listed)).toEqual([
      { path: 'wiki/index.md', text: '# Wiki', revision: 'abc', loaded: true },
    ])
  })

  it('drops stale text when the listed revision changed', () => {
    const listed = [{ path: 'wiki/index.md', text: '', revision: 'def', loaded: false }]
    const previous = [{ path: 'wiki/index.md', text: '# Wiki', revision: 'abc', loaded: true }]
    expect(retainLoadedDocs(previous, listed)).toEqual(listed)
  })
})
