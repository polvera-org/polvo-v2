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

function show(text: string) {
  const list = [link('Pricing', 'wiki/Pricing.md'), link('My Note.md', 'wiki/team/My Note.md'), link('Gone')]
  return renderToStaticMarkup(
    <MarkdownDocument
      doc={doc('wiki/team/a.md', text)}
      docs={[doc('wiki/plan.png')]}
      agents={[]}
      open={() => {}}
      links={{ path: 'wiki/team/a.md', list }}
    />,
  )
}

it('makes links to notes and files open them', () => {
  expect(show('See [[Pricing]].')).toMatch(/<button[^>]*title="wiki\/Pricing.md"[^>]*>Pricing<\/button>/)
  expect(show('**[[Pricing#Plans|the plans]]**')).toMatch(/title="wiki\/Pricing.md"[^>]*>the plans<\/button>/)
  expect(show('[x](My%20Note.md)')).toContain('title="wiki/team/My Note.md"')
  expect(show('[x](../plan.png)')).toContain('title="wiki/plan.png"')
})

it('leaves missing notes, web links and code alone', () => {
  expect(show('[[Gone]]')).toContain('note-link-missing')
  expect(show('[x](https://a.b)')).toContain('<a href="https://a.b">x</a>')
  expect(show('`[[Pricing]]`')).toContain('<code>[[Pricing]]</code>')
})
