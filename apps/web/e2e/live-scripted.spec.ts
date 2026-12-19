import { spawn, type ChildProcess } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test, type BrowserContext, type Page } from '@playwright/test'

const PORT = 4199
const BASE_URL = `http://127.0.0.1:${PORT}`

async function waitForServer(pairingCodePath: string, timeoutMs = 15_000): Promise<string> {
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    if (existsSync(pairingCodePath)) {
      try {
        const res = await fetch(`${BASE_URL}/api/v1/health`)
        if (res.status === 401 || res.status === 200) {
          const code = readFileSync(pairingCodePath, 'utf8').trim()
          if (code) return code
        }
      } catch {
        // Server still starting.
      }
    }
    await new Promise((r) => setTimeout(r, 100))
  }
  throw new Error('Timed out waiting for Polvo scripted server to start')
}

function getDuplicates(items: string[]): string[] {
  const seen = new Set<string>()
  const dups: string[] = []
  for (const item of items) {
    if (seen.has(item)) dups.push(item)
    seen.add(item)
  }
  return dups
}

test.describe.serial('Live scripted backend integration', () => {
  test.use({ viewport: { width: 1440, height: 900 } })

  let serverProc: ChildProcess | null = null
  let dataDir = ''
  let context: BrowserContext
  let page: Page

  test.beforeAll(async ({ browser }) => {
    dataDir = mkdtempSync(join(tmpdir(), 'polvo-e2e-scripted-'))
    const binary = resolve(process.cwd(), 'target/debug/polvo')
    serverProc = spawn(
      binary,
      [
        'serve',
        '--runtime',
        'scripted',
        '--scripted-delay-ms',
        '220',
        '--data-dir',
        dataDir,
        '--port',
        String(PORT),
        '--dev-space',
        's1',
      ],
      {
        stdio: ['ignore', 'pipe', 'pipe'],
      },
    )

    const pairingCode = await waitForServer(join(dataDir, 'pairing-code'))
    context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
    page = await context.newPage()
    await page.goto(BASE_URL)

    // Pair through the browser UI using the one-time pairing code.
    const pairInput = page.getByRole('textbox', { name: 'Pairing code' })
    await expect(pairInput).toBeVisible({ timeout: 10_000 })
    await pairInput.fill(pairingCode)
    await page.getByRole('button', { name: 'Pair' }).click()

    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(chatPane.getByText('Live', { exact: true })).toBeVisible({ timeout: 10_000 })
  })

  test.afterAll(async () => {
    await context?.close()
    if (serverProc && !serverProc.killed) {
      serverProc.kill('SIGTERM')
      await new Promise<void>((resolveExit) => {
        serverProc?.once('exit', () => resolveExit())
        setTimeout(() => resolveExit(), 3_000)
      })
    }
    if (dataDir) {
      rmSync(dataDir, { recursive: true, force: true })
    }
  })

  test('sends a message and receives a streamed scripted reply', async () => {
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    const prompt = 'First live turn'

    await composer.fill(prompt)
    await chatPane.getByRole('button', { name: 'Send message' }).click()

    const transcript = chatPane.getByRole('log', { name: 'Conversation' })
    await expect(transcript.getByText(prompt, { exact: true })).toBeVisible({ timeout: 5_000 })
    await expect(
      transcript.getByText('Acknowledged: First live turn. Scripted reply complete.'),
    ).toBeVisible({ timeout: 10_000 })
    await expect(chatPane.getByRole('button', { name: 'Send message' })).toBeVisible()
  })

  test('recovers from SSE abort mid-output with exactly one answer and preserves draft', async () => {
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const transcript = chatPane.getByRole('log', { name: 'Conversation' })
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    const prompt = 'Reconnect turn'
    const draft = 'Unsent draft during reconnect'

    let abortStream = false
    await page.route('**/api/v1/spaces/*/events*', async (route) => {
      if (abortStream) {
        await route.abort('failed')
        return
      }
      await route.continue()
    })

    await composer.fill(prompt)
    await chatPane.getByRole('button', { name: 'Send message' }).click()

    // Wait until the turn starts streaming/thinking, then abort SSE reconnects temporarily.
    await expect(chatPane.getByRole('button', { name: 'Stop run' })).toBeVisible({
      timeout: 5_000,
    })
    abortStream = true
    await composer.fill(draft)

    // Trigger reconnect by forcing browser online after lifting the route abort.
    await page.waitForTimeout(300)
    abortStream = false
    await page.evaluate(() => {
      window.dispatchEvent(new Event('online'))
    })

    await expect(
      transcript.getByText('Acknowledged: Reconnect turn. Scripted reply complete.'),
    ).toBeVisible({ timeout: 10_000 })
    await expect(composer).toHaveValue(draft)

    const matchingAnswers = await transcript
      .locator('.pv-content-agent-message p')
      .allTextContents()
    expect(
      matchingAnswers.filter((t) =>
        t.includes('Acknowledged: Reconnect turn. Scripted reply complete.'),
      ),
    ).toHaveLength(1)

    await composer.fill('')
    await page.unroute('**/api/v1/spaces/*/events*')
  })

  test('reloads the page mid-run and still shows the thread with no duplicates', async () => {
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    const prompt = 'Reload mid-run turn'

    await composer.fill(prompt)
    await chatPane.getByRole('button', { name: 'Send message' }).click()
    await expect(chatPane.getByRole('button', { name: 'Stop run' })).toBeVisible({
      timeout: 5_000,
    })

    // Reload while the scripted turn is actively running.
    await page.reload()

    const reloadedPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const transcript = reloadedPane.getByRole('log', { name: 'Conversation' })
    await expect(reloadedPane.getByText('Live', { exact: true })).toBeVisible({ timeout: 10_000 })
    await expect(
      transcript.getByText('Acknowledged: Reload mid-run turn. Scripted reply complete.'),
    ).toBeVisible({ timeout: 10_000 })

    const userTexts = await transcript.locator('.pv-content-user .pv-content-bubble p').allTextContents()
    const agentTexts = await transcript.locator('.pv-content-agent-message p').allTextContents()
    expect(getDuplicates(userTexts)).toEqual([])
    expect(getDuplicates(agentTexts)).toEqual([])
  })

  test('stops/cancels a second turn and shows cancelled outcome with no duplicates', async () => {
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const transcript = chatPane.getByRole('log', { name: 'Conversation' })
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    const prompt = 'Cancel this turn'

    await composer.fill(prompt)
    await chatPane.getByRole('button', { name: 'Send message' }).click()

    const stopButton = chatPane.getByRole('button', { name: 'Stop run' })
    await expect(stopButton).toBeVisible({ timeout: 5_000 })
    await stopButton.click()

    await expect(transcript.locator('.pv-live-run-outcome[data-outcome="cancelled"]')).toBeVisible({
      timeout: 10_000,
    })
    await expect(chatPane.getByRole('button', { name: 'Send message' })).toBeVisible({
      timeout: 10_000,
    })

    // Verify no duplicate messages across the entire thread.
    const userTexts = await transcript.locator('.pv-content-user .pv-content-bubble p').allTextContents()
    const agentTexts = await transcript.locator('.pv-content-agent-message p').allTextContents()
    expect(getDuplicates(userTexts)).toEqual([])
    expect(getDuplicates(agentTexts)).toEqual([])
  })

  test('enumerates three destinations and Settings sections on desktop and a narrow screen', async () => {
    const mainNav = page.getByRole('navigation', { name: 'Main' })
    await expect(mainNav.getByRole('button')).toHaveCount(3)
    await expect(page.getByText('Live space')).toHaveCount(0)
    await expect(page.getByRole('button', { name: /Atlas Studio/ })).toHaveCount(0)

    await mainNav.getByRole('button', { name: 'Settings' }).click()
    for (const section of ['Space', 'Agents', 'Skills', 'Credentials', 'Appearance']) {
      await expect(page.getByRole('button', { name: section, exact: true }).first()).toBeVisible()
    }
    await page.getByRole('button', { name: 'Agents', exact: true }).click()
    await expect(page.getByRole('heading', { name: 'Agents' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Space access' })).toBeVisible()

    await page.setViewportSize({ width: 390, height: 844 })
    await expect(page.getByRole('navigation', { name: 'Main' }).getByRole('button')).toHaveCount(3)
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
    )
    expect(overflow).toBe(false)

    await page.emulateMedia({ reducedMotion: 'reduce' })
    await page.keyboard.press('Tab')
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: 'Workspace' }).click()
  })
})
