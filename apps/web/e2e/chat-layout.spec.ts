import { mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type BrowserContext, type Page } from '@playwright/test'
import { signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

const SHOT_DIR = process.env.POLVO_E2E_SHOTS
const LONG_OUTPUT = JSON.stringify({
  files: Array.from({ length: 12 }, (_, i) => `projects/atlas/src/components/deep/file-${i}.tsx`),
  token: 'x'.repeat(400),
})

test.describe.serial('Chat layout', () => {
  let polvo: Polvo
  let context: BrowserContext
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4212, 20)
    context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
    page = await context.newPage()
    await signIn(page, polvo)
    await skipOnboarding(page)
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    await chatPane.getByRole('textbox', { name: 'Message Polvo' }).fill('Layout turn')
    await chatPane.getByRole('button', { name: 'Send message' }).click()
    await expect(chatPane.getByText('Acknowledged: Layout turn.')).toBeVisible({ timeout: 10_000 })

    // The scripted runtime's tool call is short, so give the reloaded run a long one.
    await page.route('**/api/v1/spaces/*/threads/*', async (route) => {
      const response = await route.fetch()
      const snapshot = await response.json()
      snapshot.tools = [{ ...snapshot.tools[0], input: { path: LONG_OUTPUT }, output: LONG_OUTPUT }]
      await route.fulfill({ response, json: snapshot })
    })
    await page.reload()
    await chatPane.locator('.pv-tool').click()
    await expect(chatPane.locator('.pv-tool-details')).toBeVisible({ timeout: 10_000 })
  })

  test.afterAll(async () => {
    await context?.close()
    await polvo?.stop()
  })

  const sizes = [
    [1440, 900],
    [1280, 800],
    [800, 600],
    [390, 844],
  ] as const
  for (const [width, height] of sizes) {
    for (const theme of ['light', 'dark'] as const) {
      test(`messages and composer share one column, nothing overflows (${width}x${height}, ${theme})`, async () => {
        await page.setViewportSize({ width, height })
        await page.evaluate((value) => (document.documentElement.dataset.theme = value), theme)
        const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
        if (SHOT_DIR) {
          mkdirSync(SHOT_DIR, { recursive: true })
          await page.screenshot({ path: join(SHOT_DIR, `chat-${width}x${height}-${theme}.png`) })
        }
        const transcript = await chatPane.getByRole('log', { name: 'Conversation' }).boundingBox()
        const composer = await chatPane.locator('.pv-content-compose-area').boundingBox()
        const pane = await chatPane.boundingBox()
        if (!transcript || !composer || !pane) throw new Error('missing bounding box')

        expect(Math.abs(transcript.x - composer.x)).toBeLessThanOrEqual(1)
        expect(Math.abs(transcript.width - composer.width)).toBeLessThanOrEqual(1)
        // Centred in the pane.
        const centre = pane.x + pane.width / 2
        expect(Math.abs(transcript.x + transcript.width / 2 - centre)).toBeLessThanOrEqual(1)

        const overflowing = await page.evaluate(() =>
          [document.documentElement, ...document.querySelectorAll('.pv-content-scroll, .pv-tool, .pv-tool-details')]
            .filter((el) => el.scrollWidth > el.clientWidth + 1)
            .map((el) => el.className || el.tagName),
        )
        expect(overflowing).toEqual([])
        for (const tool of await chatPane.locator('.pv-tool, .pv-tool-details').all()) {
          const box = await tool.boundingBox()
          expect(box!.x + box!.width).toBeLessThanOrEqual(transcript.x + transcript.width + 1)
        }
      })
    }
  }
})
