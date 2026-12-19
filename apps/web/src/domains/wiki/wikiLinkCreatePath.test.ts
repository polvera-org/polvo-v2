import { describe, expect, it } from 'vitest'
import {
  isCreatableUnresolvedStatus,
  wikiRelPathFromLinkTarget,
  wikiStarterMarkdown,
  wikiUiPathFromLinkTarget,
} from './wikiLinkCreatePath'

describe('wikiLinkCreatePath', () => {
  it('flags creatable unresolved statuses', () => {
    expect(isCreatableUnresolvedStatus('unresolved')).toBe(true)
    expect(isCreatableUnresolvedStatus('missing')).toBe(true)
    expect(isCreatableUnresolvedStatus('ambiguous')).toBe(false)
    expect(isCreatableUnresolvedStatus('resolved')).toBe(false)
  })

  it('derives wiki paths like the server resolver (relative then md suffix)', () => {
    expect(wikiUiPathFromLinkTarget('missing-note', 'wiki/a.md')).toBe('wiki/missing-note.md')
    expect(wikiRelPathFromLinkTarget('dup', 'wiki/a.md')).toBe('dup.md')
    expect(wikiUiPathFromLinkTarget('nested/foo', 'wiki/notes/a.md')).toBe('wiki/notes/nested/foo.md')
    expect(wikiUiPathFromLinkTarget('./local', 'wiki/notes/a.md')).toBe('wiki/notes/local.md')
    expect(wikiUiPathFromLinkTarget('wiki/explicit.md', 'wiki/a.md')).toBe('wiki/explicit.md')
    expect(wikiUiPathFromLinkTarget('../secret', 'wiki/a.md')).toBeNull()
  })

  it('builds starter markdown from display text or slug', () => {
    expect(wikiStarterMarkdown('wiki/foo-bar.md')).toBe('# foo bar\n')
    expect(wikiStarterMarkdown('wiki/foo-bar.md', 'Nice title')).toBe('# Nice title\n')
  })
})