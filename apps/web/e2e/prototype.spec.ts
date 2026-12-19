import { createServer, type Server } from 'node:http'
import { existsSync, readFileSync } from 'node:fs'
import { extname, join, resolve } from 'node:path'
import { expect, test } from '@playwright/test'

const MIME: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.woff2': 'font/woff2',
  '.json': 'application/json',
}

let staticServer: Server
let appUrl = ''

test.beforeAll(async () => {
  const distDir = resolve(process.cwd(), 'apps/web/dist')
  staticServer = createServer((req, res) => {
    const reqPath = (req.url ?? '/').split('?')[0]
    if (reqPath.startsWith('/api/')) {
      res.writeHead(404, { 'Content-Type': 'application/json' })
      res.end('{"error":"no backend"}')
      return
    }
    const candidate = reqPath === '/' ? 'index.html' : reqPath.replace(/^\/+/, '')
    const full = join(distDir, candidate)
    const target = existsSync(full) && !candidate.includes('..') ? full : join(distDir, 'index.html')
    const data = readFileSync(target)
    res.writeHead(200, { 'Content-Type': MIME[extname(target)] ?? 'application/octet-stream' })
    res.end(data)
  })
  await new Promise<void>((resolveReady) => {
    staticServer.listen(0, '127.0.0.1', () => resolveReady())
  })
  const addr = staticServer.address()
  if (!addr || typeof addr === 'string') throw new Error('failed to bind static server')
  appUrl = `http://127.0.0.1:${addr.port}`
})

test.afterAll(async () => {
  if (staticServer) {
    await new Promise<void>((resolveClosed) => staticServer.close(() => resolveClosed()))
  }
})

test.describe('No backend fallback', () => {
  test('asks to start the Polvo server instead of loading a demo space', async ({ page }) => {
    await page.goto(appUrl)
    await expect(page.getByRole('heading', { name: 'Start the Polvo server' })).toBeVisible()
    await expect(page.getByText(/cargo run -p polvo -- serve --runtime live --port 4141/)).toBeVisible()
    await expect(page.getByRole('button', { name: /Atlas Studio/ })).toHaveCount(0)
  })

  test('keeps the unavailable screen usable on a narrow viewport', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto(appUrl)
    await expect(page.getByRole('heading', { name: 'Start the Polvo server' })).toBeVisible()
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
    )
    expect(overflow).toBe(false)
  })
})
