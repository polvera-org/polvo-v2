import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { markdownToHtml } from './markdown'

describe('markdownToHtml', () => {
  it('renders headings, paragraphs and lists', () => {
    expect(markdownToHtml('# Title\n\nOne\ntwo.\n\n- a\n- b\n\n## Next')).toBe(
      '<h1>Title</h1>\n<p>One two.</p>\n<ul>\n<li>a</li>\n<li>b</li>\n</ul>\n<h2>Next</h2>',
    )
  })

  it('renders bold, code and links, and escapes the rest', () => {
    const html = markdownToHtml('**Bold** `a<b` [terms](https://polvo.work/terms) & hello@polvo.work')
    expect(html).toContain('<strong>Bold</strong>')
    expect(html).toContain('<code>a&lt;b</code>')
    expect(html).toContain('<a href="/terms">terms</a>')
    expect(html).toContain('&amp;')
    expect(html).toContain('<a href="mailto:hello@polvo.work">hello@polvo.work</a>')
  })

  it.each(['terms', 'privacy'])('leaves no Markdown mark in the %s page', (name) => {
    const html = markdownToHtml(readFileSync(fileURLToPath(new URL(`../../legal/${name}.md`, import.meta.url)), 'utf8'))
    expect(html).toMatch(/^<h1>/)
    expect(html.replace(/<[^>]+>/g, '')).not.toMatch(/\*\*|^#|^- |\]\(/m)
  })
})
