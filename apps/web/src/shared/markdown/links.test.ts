import { describe, expect, it } from 'vitest'
import { allowedLink, linkAddress } from './links'

describe('the address of a link', () => {
  it.each(['https://a.b', 'HTTP://a.b', 'mailto:a@b.co', '../a.md', '/a/b', '#part', '?x=1', '//host/a', 'my file.pdf', ''])(
    'can be %j',
    (href) => expect(allowedLink(href)).toBe(true),
  )

  it.each(['javascript:alert(1)', 'JavaScript:alert(1)', 'java\tscript:alert(1)', '\u0001javascript:x', 'java\u200bscript:x', ' data:text/html,x', 'vbscript:x', 'obsidian://open'])(
    'cannot be %j',
    (href) => {
      expect(allowedLink(href)).toBe(false)
      expect(linkAddress(href)).toBeNull()
    },
  )

  it.each([
    ['example.com', 'https://example.com'],
    [' example.com/a?b#c ', 'https://example.com/a?b#c'],
    ['github.com/a/README.md', 'https://github.com/a/README.md'],
    ['www.x.org/a', 'https://www.x.org/a'],
    ['a@b.co', 'mailto:a@b.co'],
    ['localhost:3000', 'http://localhost:3000'],
    ['localhost:3000/a', 'http://localhost:3000/a'],
    ['example.com:8080', 'http://example.com:8080'],
    ['http://example.com', 'http://example.com'],
    ['mailto:a@b.co', 'mailto:a@b.co'],
  ])('is made from %j', (typed, href) => expect(linkAddress(typed)).toBe(href))

  it.each(['report.pdf', 'data.csv', 'notes/plan.txt', 'notes.md', 'run.sh', 'scripts/run.sh', '../a.md', '#part', 'My note'])(
    'stays the name of a file: %j',
    (typed) => expect(linkAddress(typed)).toBe(typed),
  )

  it('stays the name of a file that is there', () => {
    expect(linkAddress('site.com', (href) => href === 'site.com')).toBe('site.com')
  })
})
