import { join } from 'node:path'
import { expect, test, type BrowserContext, type Page } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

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

  let polvo: Polvo
  let context: BrowserContext
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4199, 220, '--dev-space', 's1')
    context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
    page = await context.newPage()
    await page.addInitScript(() => {
      const streams: EventSource[] = []
      window.EventSource = class extends EventSource {
        constructor(url: string | URL, init?: EventSourceInit) {
          super(url, init)
          streams.push(this)
        }
      }
      Object.assign(window, { streams })
    })
    await signIn(page, polvo)

    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(chatPane).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
  })

  test.afterAll(async () => {
    await context?.close()
    await polvo?.stop()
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

  test('recovers from a broken stream mid-output with exactly one answer and preserves draft', async () => {
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const transcript = chatPane.getByRole('log', { name: 'Conversation' })
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    const prompt = 'Reconnect turn'
    const draft = 'Unsent draft during reconnect'

    await composer.fill(prompt)
    await chatPane.getByRole('button', { name: 'Send message' }).click()

    await expect(chatPane.getByRole('button', { name: 'Stop run' })).toBeVisible({
      timeout: 5_000,
    })
    await composer.fill(draft)

    // The page closes a stream that reports an error, so it misses the events until it opens a new one.
    await page.evaluate(() => {
      const { streams } = window as unknown as { streams: EventSource[] }
      streams.at(-1)!.dispatchEvent(new Event('error'))
    })
    await expect(chatPane).not.toHaveAttribute('data-status', 'connected')
    await expect(chatPane).toHaveAttribute('data-status', 'connected')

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
    await expect(reloadedPane).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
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

    await expect(transcript.locator('.pv-run-outcome[data-outcome="cancelled"]')).toBeVisible({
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

  test('shows file results beside their run after a reload, with not_saved standing out', async ({}, testInfo) => {
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    await composer.fill('File results turn')
    await chatPane.getByRole('button', { name: 'Send message' }).click()
    const reply = 'Acknowledged: File results turn. Scripted reply complete.'
    await expect(chatPane.getByText(reply)).toBeVisible({ timeout: 10_000 })

    // The scripted runtime does not save files, so add file_syncs to the reloaded snapshot.
    await page.route('**/api/v1/spaces/*/threads/*', async (route) => {
      const response = await route.fetch()
      const snapshot = await response.json()
      const run_id = snapshot.messages.findLast((m: { role: string }) => m.role === 'assistant').run_id
      snapshot.file_syncs = [
        {
          run_id,
          agent_id: snapshot.thread.agent_id,
          items: [
            { kind: 'memory', action: 'saved', path: 'memory/clients.md' },
            { kind: 'identity', action: 'proposed', path: 'SOUL.md' },
            {
              kind: 'skill',
              action: 'not_saved',
              path: 'skills/reports',
              reason: 'Another skill already has this name.',
              draft: 'agents/agent/drafts/skills/reports',
            },
          ],
        },
      ]
      await route.fulfill({ response, json: snapshot })
    })
    await page.reload()

    const rows = page.getByRole('region', { name: 'Chat with Polvo' }).locator('.pv-file')
    await expect(page.getByText(reply)).toBeVisible({ timeout: 10_000 })
    await expect(rows).toHaveCount(2)
    await expect(rows.first()).toContainText('Saved')
    await expect(rows.first()).toContainText('memory/clients.md')
    const notSaved = page.getByRole('alert').filter({ hasText: 'Not saved' })
    await expect(notSaved).toContainText('Another skill already has this name.')
    await expect(notSaved).toContainText('agents/agent/drafts/skills/reports')
    await expect(page.getByText('SOUL.md')).toHaveCount(0)

    for (const theme of ['light', 'dark']) {
      await page.evaluate((t) => (document.documentElement.dataset.theme = t), theme)
      await notSaved.scrollIntoViewIfNeeded()
      await page
        .getByRole('region', { name: 'Chat with Polvo' })
        .screenshot({ path: testInfo.outputPath(`file-results-${theme}.png`) })
    }
    await page.evaluate(() => (document.documentElement.dataset.theme = 'light'))
    await page.unroute('**/api/v1/spaces/*/threads/*')
  })

  test('enumerates the six destinations and Settings sections on desktop and a narrow screen', async () => {
    // The dev space has no folder, so its agents have no settings to show.
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { name: 'With settings', root_path: join(polvo.home, 'with-settings') },
    })
    expect(created.ok(), await created.text()).toBe(true)
    const open = async (space: string) => {
      await page.evaluate((id) => localStorage.setItem('pv2.live-space', JSON.stringify(id)), space)
      await page.reload()
    }
    await open((await created.json()).id)

    const mainNav = page.getByRole('navigation', { name: 'Main' })
    await expect(mainNav.getByRole('button')).toHaveCount(7)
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
    // On a phone the rail is the bar at the bottom.
    await expect(page.locator('nav.dock')).toHaveCount(0)
    await expect(page.getByRole('navigation', { name: 'Main' }).getByRole('button')).toHaveCount(7)
    await expect(page.getByRole('button', { name: 'Space access' })).toBeVisible()
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
    )
    expect(overflow).toBe(false)

    await page.emulateMedia({ reducedMotion: 'reduce' })
    await page.keyboard.press('Tab')
    await page.setViewportSize({ width: 1440, height: 900 })
    await open('space_s1')
    await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: 'Workspace' }).click()
  })

  test('starts a new chat from the agent menu, opens the main one beside it, and keeps both after a reload', async () => {
    const chats = page.getByRole('list', { name: 'Polvo chats' }).getByRole('listitem')
    const before = await chats.count()
    await page.getByRole('button', { name: 'Actions for Polvo' }).click()
    await page.getByRole('button', { name: 'Create new chat' }).click()
    await expect(chats).toHaveCount(before + 1)

    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    await chatPane.getByRole('textbox', { name: 'Message Polvo' }).fill('Hello from a new chat')
    await chatPane.getByRole('button', { name: 'Send message' }).click()
    await expect(chatPane.getByText('Acknowledged: Hello from a new chat.')).toBeVisible()

    await page.getByRole('button', { name: 'Tab actions and groups' }).click()
    await page.getByRole('menuitem', { name: 'Split right' }).click()
    // A split asks who to open beside, and starts no conversation by itself.
    const team = page.getByRole('region', { name: 'Your team' })
    await expect(team).toBeVisible()
    await expect(chats).toHaveCount(before + 1)
    await team.getByRole('button', { name: 'Open chat with Polvo' }).click()
    await expect(team).toHaveCount(0)
    await expect(chatPane.getByRole('textbox', { name: 'Message Polvo' })).toHaveCount(2)
    await expect(chats).toHaveCount(before + 1)

    await page.reload()
    await expect(chatPane.getByRole('textbox', { name: 'Message Polvo' })).toHaveCount(2)
    await expect(chatPane.getByText('Acknowledged: Hello from a new chat.')).toBeVisible()
    await expect(chats).toHaveCount(before + 1)

    const openStreams = await page.evaluate(
      () =>
        (window as unknown as { streams: EventSource[] }).streams.filter(
          (stream) => stream.readyState !== EventSource.CLOSED,
        ).length,
    )
    expect(openStreams).toBe(1)
  })
})
