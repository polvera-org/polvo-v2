import { describe, expect, it } from 'vitest'
import { apiToUiPath, fileEntryUiPath, uiPathToApi } from './spaceFilePaths'

describe('space file path mapping', () => {
  it('maps wiki, agents, skills, and project UI paths to API roots', () => {
    expect(uiPathToApi('wiki/foo.md')).toEqual({ root: 'wiki', path: 'foo.md' })
    expect(uiPathToApi('agents/polvo/SOUL.md')).toEqual({ root: 'agents', path: 'polvo/SOUL.md' })
    expect(uiPathToApi('skills/Research/SKILL.md')).toEqual({
      root: 'skills',
      path: 'Research/SKILL.md',
    })
    expect(uiPathToApi('projects/Atlas/Roadmap.md')).toEqual({
      root: 'projects',
      path: 'Atlas/Roadmap.md',
    })
  })

  it('rebuilds UI paths from API roots', () => {
    expect(apiToUiPath('wiki', 'foo.md')).toBe('wiki/foo.md')
    expect(fileEntryUiPath({ root: 'agents', path: 'polvo/SOUL.md' })).toBe('agents/polvo/SOUL.md')
    expect(fileEntryUiPath({ root: 'wiki', path: 'Index.md', full_path: 'wiki/Index.md' })).toBe(
      'wiki/Index.md',
    )
  })

  it('rejects traversal and unknown roots', () => {
    expect(uiPathToApi('wiki/../secret.md')).toBeNull()
    expect(uiPathToApi('tmp/notes.md')).toBeNull()
    expect(uiPathToApi('wiki')).toBeNull()
  })
})
