import { mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type BrowserContext, type Locator, type Page } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

const SHOT_DIR = process.env.POLVO_E2E_SHOTS

function overflow(scroller: Locator) {
  return scroller.evaluate((el) => ({ scroll: el.scrollHeight, client: el.clientHeight }))
}

// The app stores the theme in data-theme on the root element.
function setTheme(page: Page, theme: 'light' | 'dark') {
  return page.evaluate((value) => {
    document.documentElement.dataset.theme = value
  }, theme)
}

async function boundingBoxes(scroller: Locator, empty: Locator) {
  const [s, e] = await Promise.all([scroller.boundingBox(), empty.boundingBox()])
  if (!s || !e) throw new Error('missing bounding box')
  return { scroller: s, empty: e }
}

test.describe.serial('Empty chat layout', () => {
  let polvo: Polvo
  let context: BrowserContext
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4203, 20)
    context = await browser.newContext({ viewport: { width: 1280, height: 800 } })
    page = await context.newPage()
    await signIn(page, polvo)
    // A space with a folder on disk is what produces the context line.
    await page.getByRole('textbox', { name: 'Space folder path' }).fill(join(polvo.dataDir, 'space'))
    await page.getByRole('button', { name: 'Create or open space' }).click()
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(chatPane.getByText('Live', { exact: true })).toBeVisible({ timeout: 10_000 })
  })

  test.afterAll(async () => {
    await context?.close()
    await polvo?.stop()
  })

  for (const scheme of ['light', 'dark'] as const) {
    for (const height of [800, 480]) {
      test(`empty chat does not scroll and stays centred (${scheme}, ${height}px high)`, async () => {
        await setTheme(page, scheme)
        await page.setViewportSize({ width: 1280, height })
        const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
        const scroller = chatPane.locator('.pv-content-scroll')
        const empty = scroller.locator('.pv-content-empty')
        await expect(empty).toBeVisible()
        // The context line above the empty state is what pushed it past the view.
        await expect(chatPane.getByTestId('context-summary')).toBeVisible()

        const { scroll, client } = await overflow(scroller)
        expect(scroll).toBeLessThanOrEqual(client)

        // The empty state fills the room left under the context line, so its
        // centre matches the centre of the free space.
        const { scroller: s, empty: e } = await boundingBoxes(scroller, empty)
        expect(Math.abs(e.y + e.height / 2 - (s.y + s.height / 2))).toBeLessThanOrEqual(
          Math.max(24, s.height * 0.1),
        )
        expect(e.y + e.height).toBeLessThanOrEqual(s.y + s.height + 1)

        if (SHOT_DIR) {
          mkdirSync(SHOT_DIR, { recursive: true })
          await page.screenshot({ path: join(SHOT_DIR, `empty-chat-${scheme}-${height}.png`) })
        }
      })
    }
  }

  test('a chat with messages still scrolls when the window is short', async () => {
    await setTheme(page, 'light')
    await page.setViewportSize({ width: 1280, height: 480 })
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const scroller = chatPane.locator('.pv-content-scroll')
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })

    for (let turn = 1; turn <= 3; turn += 1) {
      const prompt = `Overflow turn ${turn}`
      await composer.fill(prompt)
      await chatPane.getByRole('button', { name: 'Send message' }).click()
      await expect(
        chatPane.getByText(`Acknowledged: ${prompt}. Scripted reply complete.`),
      ).toBeVisible({ timeout: 10_000 })
      await expect(chatPane.getByRole('button', { name: 'Send message' })).toBeVisible()
    }

    await expect(scroller.locator('.pv-content-empty')).toHaveCount(0)
    const { scroll, client } = await overflow(scroller)
    expect(scroll).toBeGreaterThan(client)
  })
})
