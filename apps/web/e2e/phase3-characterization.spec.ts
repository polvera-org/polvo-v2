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

test.describe('Phase 3.1 Desktop characterization (1440×900)', () => {
  test.use({ viewport: { width: 1440, height: 900 } })

  test.beforeEach(async ({ page }) => {
    await page.addInitScript(() => {
      window.localStorage.clear()
      window.sessionStorage.clear()
    })
    await page.goto(appUrl)
  })

  test('enumerates exactly three destinations and five Settings sections with theme toggle', async ({
    page,
  }) => {
    const mainNav = page.getByRole('navigation', { name: 'Main' })
    const navButtons = mainNav.getByRole('button')
    await expect(navButtons).toHaveCount(3)
    const labels = await navButtons.evaluateAll((els) =>
      els.map((el) => el.getAttribute('aria-label') ?? el.textContent?.trim() ?? ''),
    )
    expect(labels).toEqual(['Overview', 'Workspace', 'Settings'])

    // Space switcher is separate from destinations
    await expect(page.getByRole('button', { name: /Atlas Studio/ })).toBeVisible()

    // Navigate to Settings and verify 5 sections
    await mainNav.getByRole('button', { name: 'Settings' }).click()
    for (const sec of ['Space', 'Agents', 'Skills', 'Credentials', 'Appearance']) {
      await expect(page.getByRole('button', { name: sec, exact: true }).first()).toBeVisible()
    }

    // Appearance switches Light/Dark
    await page.getByRole('button', { name: 'Appearance', exact: true }).click()
    await page.getByRole('button', { name: /Dark/i }).click()
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
    await page.getByRole('button', { name: /Light/i }).click()
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light')
  })
})

test.describe('Phase 3.1 Mobile characterization (390×844)', () => {
  test.use({ viewport: { width: 390, height: 844 } })

  test('has exactly three destinations and zero horizontal overflow', async ({ page }) => {
    await page.addInitScript(() => {
      window.localStorage.clear()
      window.sessionStorage.clear()
    })
    await page.goto(appUrl)

    const mainNav = page.getByRole('navigation', { name: 'Main' })
    await expect(mainNav.getByRole('button')).toHaveCount(3)

    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
    )
    expect(overflow).toBe(false)
  })
})
