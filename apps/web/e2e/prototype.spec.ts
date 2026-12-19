import { createServer, type Server } from 'node:http'
import { existsSync, readFileSync } from 'node:fs'
import { extname, join, resolve } from 'node:path'
import { expect, test } from '@playwright/test'

/**
 * Characterization specs for the current Atlas Studio prototype.
 *
 * These lock in observed Wave 1 behavior (desktop + mobile shell,
 * chat send + simulated delayed reply, preview vs kept tabs, and
 * workspace file tree browsing) before Phase 1 refactors replace
 * mock storage with live backend contracts.
 */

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

test.describe('Desktop prototype (1440×900)', () => {
  test.use({ viewport: { width: 1440, height: 900 } })

  test.beforeEach(async ({ page }) => {
    await page.addInitScript(() => {
      window.localStorage.clear()
      window.sessionStorage.clear()
    })
    await page.goto(appUrl)
  })

  test('loads Atlas Studio workspace shell with agents sidebar, center pane, and files sidebar', async ({
    page,
  }) => {
    await expect(page).toHaveTitle('Workspace · Atlas Studio · Polvo')

    // Main navigation dock
    const mainNav = page.getByRole('navigation', { name: 'Main' })
    await expect(mainNav).toBeVisible()
    await expect(mainNav.getByRole('button', { name: 'Overview' })).toBeVisible()
    await expect(mainNav.getByRole('button', { name: 'Workspace' })).toHaveAttribute(
      'aria-current',
      'page',
    )
    await expect(mainNav.getByRole('button', { name: 'Settings' })).toBeVisible()

    // Header chrome
    await expect(page.getByRole('button', { name: /Atlas Studio/ })).toBeVisible()
    await expect(page.getByText('Demo space')).toBeVisible()
    await expect(page.getByRole('button', { name: 'Search workspace' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Workspace tips' })).toBeVisible()

    // Left sidebar: Agents roster
    const roster = page.locator('aside.roster')
    await expect(roster).toBeVisible()
    await expect(roster.getByText('Agents', { exact: true })).toBeVisible()
    await expect(roster.getByRole('button', { name: /Polvo Orchestrator/ })).toBeVisible()
    await expect(roster.getByRole('button', { name: /Ada Engineer/ })).toBeVisible()
    await expect(roster.getByRole('button', { name: /Nova Strategist/ })).toBeVisible()
    await expect(roster.getByRole('button', { name: /Milo Designer/ })).toBeVisible()
    await expect(roster.getByRole('button', { name: 'Create agent' })).toBeVisible()
    await expect(roster.getByRole('button', { name: 'Hide agents' })).toBeVisible()

    // Center workspace: default Atlas tabs (Polvo, Launch brief.md, Ada)
    const tablist = page.getByRole('tablist', { name: 'Workspace tabs' })
    await expect(tablist).toBeVisible()
    const polvoTab = tablist.getByRole('tab', { name: 'Polvo' })
    await expect(polvoTab).toHaveAttribute('aria-selected', 'true')
    await expect(tablist.getByRole('tab', { name: 'Launch brief.md' })).toBeVisible()
    await expect(tablist.getByRole('tab', { name: 'Ada' })).toBeVisible()

    // Active center pane renders Polvo chat
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(chatPane).toBeVisible()
    await expect(chatPane.getByRole('log', { name: 'Conversation' })).toBeVisible()

    // Right sidebar: Files explorer
    const explorer = page.locator('aside.explorer')
    await expect(explorer).toBeVisible()
    await expect(explorer.getByText('Files', { exact: true })).toBeVisible()
    await expect(explorer.getByRole('button', { name: 'Create file' })).toBeVisible()
    await expect(explorer.getByRole('button', { name: 'Hide files' })).toBeVisible()
    await expect(explorer.getByRole('button', { name: 'History' })).toHaveAttribute(
      'aria-expanded',
      'false',
    )
  })

  test('sends a chat message and receives a simulated reply after thinking state', async ({
    page,
  }) => {
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const transcript = chatPane.getByRole('log', { name: 'Conversation' })
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    const sendButton = chatPane.getByRole('button', { name: 'Send message' })

    // Initial state: send button disabled when draft is empty
    await expect(sendButton).toBeDisabled()

    const prompt = 'Can you check the launch brief status?'
    await composer.fill(prompt)
    await expect(sendButton).toBeEnabled()
    await sendButton.click()

    // User message appears immediately, composer clears, thinking indicator shows
    await expect(transcript.getByText(prompt)).toBeVisible()
    await expect(composer).toHaveValue('')
    await expect(transcript.getByText('Polvo is thinking…')).toBeVisible()
    await expect(sendButton).toBeDisabled()

    // Prototype replies after an 850ms timer (not streaming tokens)
    // Prompt matches /status|progress|update/ -> launchUpdate(planDocs) or matches /brief/
    await expect(transcript.getByText('Polvo is thinking…')).toBeHidden({ timeout: 5000 })
    const agentMessages = transcript.locator('.pv-content-agent-message')
    await expect(agentMessages).toHaveCount(2)
    await expect(agentMessages.last()).not.toBeEmpty()
  })

  test('single-click opens a reusable italic preview tab and double-click keeps it open', async ({
    page,
  }) => {
    const explorer = page.locator('aside.explorer')
    const tablist = page.getByRole('tablist', { name: 'Workspace tabs' })
    const tabs = tablist.getByRole('tab')

    // Initial demo layout has 3 kept tabs: Polvo, Launch brief.md, Ada
    await expect(tabs).toHaveCount(3)

    // Single-click an unopened file -> opens an italic preview tab (4 tabs total)
    const roadmapRow = explorer.locator('button.tree-open[title="projects/Atlas/Roadmap.md"]')
    await roadmapRow.click()

    await expect(tabs).toHaveCount(4)
    const roadmapTab = tablist.getByRole('tab', { name: 'Roadmap.md' })
    await expect(roadmapTab).toHaveAttribute('aria-selected', 'true')
    await expect(roadmapTab).toHaveAttribute('title', /Preview — double-click to keep/)
    await expect(roadmapTab).toHaveCSS('font-style', 'italic')
    await expect(roadmapTab.locator('..')).toHaveAttribute('data-preview', 'true')

    // Single-click another unopened file -> reuses the same preview tab slot (still 4 tabs)
    const indexRow = explorer.locator('button.tree-open[title="wiki/Index.md"]')
    await indexRow.click()

    await expect(tabs).toHaveCount(4)
    await expect(tablist.getByRole('tab', { name: 'Roadmap.md' })).toHaveCount(0)
    const indexTab = tablist.getByRole('tab', { name: 'Index.md' })
    await expect(indexTab).toHaveAttribute('aria-selected', 'true')
    await expect(indexTab).toHaveCSS('font-style', 'italic')
    await expect(indexTab.locator('..')).toHaveAttribute('data-preview', 'true')

    // Double-click the italic preview tab -> keeps it open (non-italic, data-preview=false)
    await indexTab.dblclick()

    await expect(indexTab).toHaveCSS('font-style', 'normal')
    await expect(indexTab.locator('..')).toHaveAttribute('data-preview', 'false')

    // Single-clicking another unopened file now creates a new preview tab (5 tabs total)
    const notesRow = explorer.locator('button.tree-open[title="wiki/Research notes.md"]')
    await notesRow.click()

    await expect(tabs).toHaveCount(5)
    await expect(indexTab).toBeVisible()
    const notesTab = tablist.getByRole('tab', { name: 'Research notes.md' })
    await expect(notesTab).toHaveCSS('font-style', 'italic')
    await expect(notesTab.locator('..')).toHaveAttribute('data-preview', 'true')
  })

  test('browses workspace file tree by expanding folders and opening files', async ({ page }) => {
    const explorer = page.locator('aside.explorer')

    // Default expanded folders: projects, projects/Atlas, wiki
    await expect(explorer.locator('button.tree-open[title="projects"]')).toHaveAttribute(
      'aria-expanded',
      'true',
    )
    await expect(explorer.locator('button.tree-open[title="projects/Atlas"]')).toHaveAttribute(
      'aria-expanded',
      'true',
    )
    await expect(explorer.locator('button.tree-open[title="wiki"]')).toHaveAttribute(
      'aria-expanded',
      'true',
    )

    // Collapsed folders: projects/Atlas/design, skills, agents
    const designFolder = explorer.locator('button.tree-open[title="projects/Atlas/design"]')
    await expect(designFolder).toHaveAttribute('aria-expanded', 'false')
    const brandFile = explorer.locator('button.tree-open[title="projects/Atlas/design/Brand.md"]')
    await expect(brandFile).toHaveCount(0)

    // Expand design folder and open Brand.md
    await designFolder.click()
    await expect(designFolder).toHaveAttribute('aria-expanded', 'true')
    await expect(brandFile).toBeVisible()
    await brandFile.click()

    // File view renders Markdown preview with Preview/Raw/Edit controls
    const filePane = page.locator('section.pv-content[aria-label="Brand.md"]')
    await expect(filePane).toBeVisible()
    await expect(filePane.getByRole('button', { name: 'Preview' })).toHaveAttribute(
      'aria-pressed',
      'true',
    )
    await expect(filePane.getByRole('button', { name: 'Raw' })).toHaveAttribute(
      'aria-pressed',
      'false',
    )
    await expect(filePane.getByRole('button', { name: 'Edit' })).toBeVisible()
    await expect(filePane.getByText(/Keep Atlas calm, human and practical/)).toBeVisible()

    // Collapse folder hides child file again
    await designFolder.click()
    await expect(designFolder).toHaveAttribute('aria-expanded', 'false')
    await expect(brandFile).toHaveCount(0)

    // Expand Skills top-level folder and verify SKILL.md entry
    const skillsFolder = explorer.locator('button.tree-open[title="skills"]')
    await expect(skillsFolder).toHaveAttribute('aria-expanded', 'false')
    await skillsFolder.click()
    await expect(skillsFolder).toHaveAttribute('aria-expanded', 'true')
    await expect(explorer.locator('button.tree-open[title="skills/Research"]')).toBeVisible()
  })
})

test.describe('Mobile prototype (390×844)', () => {
  test.use({ viewport: { width: 390, height: 844 } })

  test.beforeEach(async ({ page }) => {
    await page.addInitScript(() => {
      window.localStorage.clear()
      window.sessionStorage.clear()
    })
    await page.goto(appUrl)
  })

  test('loads cleanly without horizontal overflow and keeps chat/navigation accessible', async ({
    page,
  }) => {
    await expect(page).toHaveTitle('Workspace · Atlas Studio · Polvo')

    // Sidebars are collapsed into drawers by default at <= 760px
    await expect(page.locator('aside.roster')).toHaveCount(0)
    await expect(page.locator('aside.explorer')).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Show agents' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Show files' })).toBeVisible()

    // Main dock and active chat pane are visible
    await expect(page.getByRole('navigation', { name: 'Main' })).toBeVisible()
    await expect(page.getByRole('region', { name: 'Chat with Polvo' })).toBeVisible()

    // No horizontal overflow breaking viewport layout
    const overflow = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      clientWidth: document.documentElement.clientWidth,
    }))
    expect(overflow.scrollWidth).toBeLessThanOrEqual(overflow.clientWidth)
  })

  test('opens sidebar drawers, switches agent, and sends a chat message', async ({ page }) => {
    // Open Agents drawer
    await page.getByRole('button', { name: 'Show agents' }).click()
    const roster = page.locator('aside.roster')
    await expect(roster).toBeVisible()
    await expect(page.getByRole('button', { name: 'Close sidebar' })).toBeVisible()

    // Select Nova -> drawer closes and Nova chat opens
    await roster.getByRole('button', { name: /Nova Strategist/ }).click()
    await expect(roster).toHaveCount(0)

    const novaChat = page.getByRole('region', { name: 'Chat with Nova' })
    await expect(novaChat).toBeVisible()
    const composer = novaChat.getByRole('textbox', { name: 'Message Nova' })
    const transcript = novaChat.getByRole('log', { name: 'Conversation' })

    const prompt = 'Quick mobile positioning check'
    await composer.fill(prompt)
    await composer.press('Enter')

    await expect(transcript.getByText(prompt)).toBeVisible()
    await expect(transcript.getByText('Nova is thinking…')).toBeVisible()
    await expect(transcript.getByText('Nova is thinking…')).toBeHidden({ timeout: 5000 })
    await expect(transcript.locator('.pv-content-agent-message').last()).not.toBeEmpty()

    // Verify Files drawer opens and closes via backdrop
    await page.getByRole('button', { name: 'Show files' }).click()
    const explorer = page.locator('aside.explorer')
    await expect(explorer).toBeVisible()
    await page.getByRole('button', { name: 'Close sidebar' }).click({ position: { x: 16, y: 200 } })
    await expect(explorer).toHaveCount(0)
  })
})
