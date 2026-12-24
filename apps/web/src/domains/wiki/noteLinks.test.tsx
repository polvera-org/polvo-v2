import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { MarkdownDocument } from '../plans/PlanDocument'

const doc = (path: string, text = '') => ({ path, text })
const link = (raw: string, to?: string) => ({
  source_path: 'wiki/team/a.md',
  raw_target: raw,
  resolved_path: to,
  status: to ? 'resolved' : 'unresolved',
  display_text: raw,
})

function show(text: string, inWiki = true) {
  const list = [link('Pricing', 'wiki/Pricing.md'), link('My Note.md', 'wiki/team/My Note.md'), link('Gone'), link('ADR:12', 'wiki/ADR:12.md'), link('10:30 sync', 'wiki/10:30 sync.md')]
  return renderToStaticMarkup(
    <MarkdownDocument
      doc={doc('wiki/team/a.md', text)}
      docs={[doc('wiki/plan.png')]}
      agents={[]}
      open={() => {}}
      links={inWiki ? { path: 'wiki/team/a.md', list } : undefined}
    />,
  )
}

it('makes links to notes and files open them', () => {
  expect(show('See [[Pricing]].')).toMatch(/<button[^>]*title="wiki\/Pricing.md"[^>]*>Pricing<\/button>/)
  expect(show('**[[Pricing#Plans|the plans]]**')).toMatch(/title="wiki\/Pricing.md"[^>]*>the plans<\/button>/)
  expect(show('[x](My%20Note.md)')).toContain('title="wiki/team/My Note.md"')
  expect(show('[x](../plan.png)')).toContain('title="wiki/plan.png"')
})

it('leaves missing notes and code alone', () => {
  expect(show('[[Gone]]')).toContain('note-link-missing')
  expect(show('`[[Pricing]]`')).toContain('<code>[[Pricing]]</code>')
})

// The server's `a_link_to_a_web_page_is_never_a_note` has the same names.
it('takes only an address in double brackets for no note', () => {
  expect(show('[[ADR:12]]')).toContain('title="wiki/ADR:12.md"')
  expect(show('[[10:30 sync]]')).toContain('title="wiki/10:30 sync.md"')
  for (const name of ['Decision: use SQLite', 'Tel: numbers']) expect(show(`[[${name}]]`)).toContain('note-link-missing')
  for (const address of ['https://example.com/page', 'mailto:someone@example.com', '//example.com/page', 'TEL:123', 'ftp://example.com|files'])
    expect(show(`[[${address}]]`), address).not.toContain('note-link')
})

it.each([true, false])('opens a web page beside Polvo, and never loads Polvo anew (in the wiki: %s)', (inWiki) => {
  for (const address of ['https://a.b', 'mailto:a@b.c', '//a.b/c'])
    expect(show(`[x](${address})`, inWiki)).toContain(`<a href="${address}" target="_blank" rel="noopener noreferrer">x</a>`)
  // As the editor writes an address with `<` and `>`.
  expect(show('[x](<https://a.b/users/\\<id\\>>)', inWiki)).toContain('<a href="https://a.b/users/%3Cid%3E" target="_blank" rel="noopener noreferrer">x</a>')
  // Addresses that cannot be used, and one that is another link.
  for (const link of ['[x]()', '[x](tel:123)', '[x](javascript:alert(1))', '[x]([Willison](https://a.b))']) {
    const html = show(link, inWiki)
    expect(html, link).toContain('>x</span>')
    expect(html, link).not.toContain('<a')
  }
  expect(show('[x](#part)', inWiki)).toContain('<a href="#part">x</a>')
})

it('has no link to a file where Polvo cannot open it', () => {
  expect(show('[x](src/a.ts)', false)).not.toContain('<a')
})
