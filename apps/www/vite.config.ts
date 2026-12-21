import { readFileSync } from 'node:fs'
import { basename } from 'node:path'
import { fileURLToPath } from 'node:url'
import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vite'
import { markdownToHtml } from './src/legal/markdown'

const here = (file: string) => fileURLToPath(new URL(`./${file}`, import.meta.url))
const PAGES = ['waitlist', 'terms', 'privacy']
const LEGAL_OUTLET = '<!--legal-text-->'

/**
 * /terms and /privacy are the owner-approved Markdown in legal/, set into their pages when the
 * page is built or served, so they read without JavaScript. The dev server also answers
 * /waitlist, /terms and /privacy with their own pages, as the host does.
 */
function pages(): Plugin {
  return {
    name: 'polvo-www:pages',
    configureServer(server) {
      server.middlewares.use((req, _res, next) => {
        const [path, query] = (req.url ?? '').split('?')
        const name = path.replace(/^\/|\/$/g, '')
        if (PAGES.includes(name)) req.url = `/${name}.html${query ? `?${query}` : ''}`
        next()
      })
    },
    transformIndexHtml: {
      order: 'pre',
      handler(html, ctx) {
        if (!html.includes(LEGAL_OUTLET)) return html
        const name = basename(ctx.filename, '.html')
        return html.replace(LEGAL_OUTLET, markdownToHtml(readFileSync(here(`legal/${name}.md`), 'utf8')))
      },
    },
  }
}

export default defineConfig({
  plugins: [react(), pages()],
  build: {
    rollupOptions: {
      input: { main: here('index.html'), ...Object.fromEntries(PAGES.map((name) => [name, here(`${name}.html`)])) },
    },
  },
  server: { port: 4400, strictPort: true },
  preview: { port: 4400, strictPort: true },
})
