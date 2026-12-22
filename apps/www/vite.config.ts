import { readFileSync } from 'node:fs'
import { basename } from 'node:path'
import { fileURLToPath } from 'node:url'
import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vite'
import { en } from './src/content/en'
import { markdownToHtml } from './src/legal/markdown'
import { addressFor, type Page } from './src/locale'
import { headOf } from './src/meta'
import { THEME_KEY } from './src/theme'

const here = (file: string) => fileURLToPath(new URL(`./${file}`, import.meta.url))
const LEGAL = ['terms', 'privacy']
const LEGAL_OUTLET = '<!--legal-text-->'
/** The build swaps what is between these for each language (build.mjs). */
export const HEAD_OPEN = '<!--head-->'
export const HEAD_CLOSE = '<!--/head-->'
const BOOT_OUTLET = '<!--boot-->'

/* Before first paint: say that scripts run (the styles hide what a script will animate in), apply
   the visitor's own light or dark pick, and on a page written in two languages go to the one the
   address or the browser asks for. */
const THEME = `try{var t=localStorage.getItem(${JSON.stringify(THEME_KEY)});if(t==='light'||t==='dark')document.documentElement.dataset.theme=t}catch(e){}`
const LANGUAGE = `var to=(${addressFor.toString()})(location,navigator.languages||[navigator.language]);if(to)location.replace(to)`
const boot = (bilingual: boolean) => `<script>document.documentElement.classList.add('js');${THEME}${bilingual ? `;${LANGUAGE}` : ''}</script>`

/** Polvo's version, from the workspace's Cargo.toml. */
function polvoVersion(): string {
  const found = /^\[workspace\.package\][^[]*?^version\s*=\s*"([^"]+)"/ms.exec(readFileSync(here('../../Cargo.toml'), 'utf8'))
  if (!found) throw new Error('Cargo.toml has no [workspace.package] version')
  return found[1]
}

/**
 * Fills each page's outlets: the head (English here; the build writes the Portuguese pages), the
 * script that runs before first paint, and on /terms and /privacy the owner-approved Markdown in
 * legal/, so they read without JavaScript. The dev server answers the addresses the host does.
 */
function pages(): Plugin {
  const served: Record<string, string> = { '/pt': '/index.html', '/waitlist': '/waitlist.html', '/pt/waitlist': '/waitlist.html', '/terms': '/terms.html', '/privacy': '/privacy.html' }
  return {
    name: 'polvo-www:pages',
    configureServer(server) {
      server.middlewares.use((req, _res, next) => {
        const [path, query] = (req.url ?? '').split('?')
        const file = served[path.replace(/\/$/, '')]
        if (file) req.url = file + (query ? `?${query}` : '')
        next()
      })
    },
    transformIndexHtml: {
      order: 'pre',
      handler(html, ctx) {
        const name = basename(ctx.filename, '.html')
        const legal = LEGAL.includes(name)
        if (legal) html = html.replace(LEGAL_OUTLET, markdownToHtml(readFileSync(here(`legal/${name}.md`), 'utf8')))
        else html = html.replace(`${HEAD_OPEN}${HEAD_CLOSE}`, `${HEAD_OPEN}\n    ${headOf(name === 'waitlist' ? 'waitlist' : ('home' satisfies Page), 'en-US', en)}\n    ${HEAD_CLOSE}`)
        return html.replace(BOOT_OUTLET, boot(!legal))
      },
    },
  }
}

export default defineConfig({
  plugins: [react(), pages()],
  define: { __POLVO_VERSION__: JSON.stringify(polvoVersion()) },
  build: {
    rollupOptions: {
      input: { main: here('index.html'), waitlist: here('waitlist.html'), terms: here('terms.html'), privacy: here('privacy.html') },
    },
  },
  server: { port: 4400, strictPort: true },
  preview: { port: 4400, strictPort: true },
})
