/*
 * The legal documents use a small part of Markdown: titles, paragraphs, one level of bullets,
 * bold, code and links. This turns exactly that into HTML, at build time. Anything else in a
 * document would show as plain text, which the test of the two documents would catch.
 */

const escapeHtml = (text: string) =>
  text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')

/** polvo.work links stay on the site that serves the page, so a preview links to its own copy. */
const href = (url: string) => url.replace(/^https:\/\/polvo\.work(?=\/)/, '')

function inline(text: string): string {
  return escapeHtml(text)
    .replace(/`([^`]+)`/g, '<code>$1</code>')
    .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>')
    .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, label: string, url: string) => `<a href="${href(url)}">${label}</a>`)
    .replace(/(^|[\s(])(https:\/\/[^\s<)]*[^\s<).,])/g, (_, before: string, url: string) => `${before}<a href="${href(url)}">${url}</a>`)
    .replace(/\b([\w.]+@polvo\.work)\b/g, '<a href="mailto:$1">$1</a>')
}

export function markdownToHtml(markdown: string): string {
  const out: string[] = []
  let list = false
  const endList = () => {
    if (list) out.push('</ul>')
    list = false
  }
  for (const block of markdown.trim().split(/\n{2,}/)) {
    const lines = block.split('\n')
    const title = /^(#{1,3}) (.+)$/.exec(lines[0])
    if (title && lines.length === 1) {
      endList()
      out.push(`<h${title[1].length}>${inline(title[2])}</h${title[1].length}>`)
    } else if (lines.every((line) => line.startsWith('- '))) {
      if (!list) out.push('<ul>')
      list = true
      for (const line of lines) out.push(`<li>${inline(line.slice(2))}</li>`)
    } else {
      endList()
      out.push(`<p>${inline(lines.join(' '))}</p>`)
    }
  }
  endList()
  return out.join('\n')
}
