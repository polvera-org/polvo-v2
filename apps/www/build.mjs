/*
 * Builds the site into dist/: Vite builds the scripts and styles, then each page that exists in
 * two languages is written out as HTML, once per language (src/prerender.tsx):
 *
 *   /            index.html          /pt            pt.html
 *   /waitlist    waitlist.html       /pt/waitlist   pt/waitlist.html
 *
 * The host serves `{path}`, then `{path}.html`, then index.html, so no folder index is needed.
 */
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { build, createServer } from 'vite'

const root = dirname(fileURLToPath(import.meta.url))
const dist = join(root, 'dist')

await build({ root })

const server = await createServer({ root, server: { middlewareMode: true, hmr: false, ws: false }, appType: 'custom', logLevel: 'error' })
try {
  const { prerender } = await server.ssrLoadModule('/src/prerender.tsx')
  /* the text the visitor reads first is set in this one font file: fetch it with the page */
  const font = readdirSync(join(dist, 'assets')).find((name) => /^inter-latin-opsz-normal-.*\.woff2$/.test(name))
  if (!font) throw new Error('the build has no latin Inter file to preload')
  const preload = `<link rel="preload" as="font" type="font/woff2" href="/assets/${font}" crossorigin />`

  const templates = { home: readFileSync(join(dist, 'index.html'), 'utf8'), waitlist: readFileSync(join(dist, 'waitlist.html'), 'utf8') }
  const files = [
    ['home', 'en-US', 'index.html'],
    ['home', 'pt-BR', 'pt.html'],
    ['waitlist', 'en-US', 'waitlist.html'],
    ['waitlist', 'pt-BR', 'pt/waitlist.html'],
  ]
  for (const [page, locale, file] of files) {
    const { head, body } = prerender(page, locale)
    const swap = (html, pattern, to) => {
      if (!pattern.test(html)) throw new Error(`${file}: the template has no ${pattern}`)
      return html.replace(pattern, () => to)
    }
    let html = templates[page]
    html = swap(html, /<html lang="en-US">/, `<html lang="${locale}">`)
    html = swap(html, /<!--head-->[\s\S]*<!--\/head-->/, `${head}\n    ${preload}`)
    html = swap(html, /<div id="root"><\/div>/, `<div id="root">${body}</div>`)
    mkdirSync(dirname(join(dist, file)), { recursive: true })
    writeFileSync(join(dist, file), html)
    console.log(`prerendered ${file} (${(html.length / 1024).toFixed(1)} kB)`)
  }
} finally {
  await server.close()
}
