import { mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type BrowserContext, type Page } from '@playwright/test'
import { signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

const SHOT_DIR = process.env.POLVO_E2E_SHOTS
const MESSAGES = /\/api\/v1\/spaces\/[^/]+\/threads\/[^/?]+(\?.*)?$/

test.describe.serial('A chat that is loading', () => {
  let polvo: Polvo
  let context: BrowserContext
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4299, 20)
    context = await browser.newContext({ viewport: { width: 1280, height: 800 } })
    page = await context.newPage()
    await signIn(page, polvo)
    await skipOnboarding(page)
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    await chatPane.getByRole('textbox', { name: 'Message Polvo' }).fill('Loading turn')
    await chatPane.getByRole('button', { name: 'Send message' }).click()
    await expect(chatPane.getByText('Acknowledged: Loading turn.')).toBeVisible({ timeout: 10_000 })
  })

  test.afterAll(async () => {
    await context?.close()
    await polvo?.stop()
  })

  const sizes = [
    [1280, 800, 'light'],
    [390, 844, 'dark'],
  ] as const
  for (const [width, height, theme] of sizes) {
    test(`shows that it is loading, never the empty chat (${width}px, ${theme})`, async () => {
      await page.setViewportSize({ width, height })
      let arrive = () => {}
      const held = new Promise<void>((resolve) => (arrive = resolve))
      await page.route(MESSAGES, async (route) => {
        if (route.request().method() === 'GET') await held
        await route.continue()
      })
      await page.reload()
      await page.evaluate((value) => (document.documentElement.dataset.theme = value), theme)
      const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
      const loading = chatPane.getByRole('status').filter({ hasText: 'Loading the conversation' })
      await expect(loading).toBeAttached()
      await expect(chatPane.locator('.pv-chat-bones')).toBeVisible()
      await expect(chatPane.getByText(/^Ask Polvo anything/)).toHaveCount(0)
      // The message box is ready meanwhile.
      await expect(chatPane.getByRole('textbox', { name: 'Message Polvo' })).toBeEditable()
      const scroller = await chatPane.locator('.pv-content-scroll').evaluate((el) => ({
        wide: el.scrollWidth - el.clientWidth,
        high: el.scrollHeight - el.clientHeight,
      }))
      expect(scroller).toEqual({ wide: 0, high: 0 })
      if (SHOT_DIR) {
        mkdirSync(SHOT_DIR, { recursive: true })
        await page.waitForTimeout(600)
        await page.screenshot({ path: join(SHOT_DIR, `chat-loading-${width}-${theme}.png`) })
      }

      arrive()
      await expect(chatPane.getByText('Acknowledged: Loading turn.')).toBeVisible({ timeout: 10_000 })
      await expect(loading).toHaveCount(0)
      await page.unroute(MESSAGES)
    })
  }

  test('says so when the messages did not come', async () => {
    await page.setViewportSize({ width: 1280, height: 800 })
    await page.route(MESSAGES, (route) =>
      route.request().method() === 'GET' ? route.fulfill({ status: 500, body: '' }) : route.continue(),
    )
    await page.reload()
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(chatPane.getByText('This conversation did not load')).toBeVisible({ timeout: 10_000 })
    await expect(chatPane.getByText(/^Ask Polvo anything/)).toHaveCount(0)
    if (SHOT_DIR) await page.screenshot({ path: join(SHOT_DIR, 'chat-not-loaded.png') })

    // What was typed meanwhile stays: the page is not loaded again, only the chat.
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    await composer.fill('Typed while it failed')
    await page.unroute(MESSAGES)
    await chatPane.getByRole('button', { name: 'Try again' }).click()
    await expect(composer).toHaveValue('Typed while it failed')
    await expect(chatPane.getByText('Acknowledged: Loading turn.')).toBeVisible({ timeout: 10_000 })
  })

  test('offers to try again until a load works, also after a live reply', async () => {
    // Here the pill lies over the chat, so the chat keeps its size when the pill goes.
    await page.setViewportSize({ width: 390, height: 844 })
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    const send = chatPane.getByRole('button', { name: 'Send message' })
    // Higher than the pane, so that it matters where the reader is after the load.
    await composer.fill(`Long turn\n\n${'A line\n\n'.repeat(30)}`)
    await send.click()
    await expect(chatPane.getByText('Acknowledged: Long turn')).toBeVisible({ timeout: 10_000 })

    let loads = 0
    await page.route(MESSAGES, (route) => {
      if (route.request().method() !== 'GET') return route.continue()
      loads++
      return route.fulfill({ status: 500, body: '' })
    })
    await page.reload()
    await expect(chatPane.getByText('This conversation did not load')).toBeVisible({ timeout: 10_000 })
    await composer.fill('Live turn')
    await send.click()
    const reply = chatPane.getByText('Acknowledged: Live turn')
    await expect(reply).toBeVisible({ timeout: 10_000 })
    await composer.fill('Typed while it failed')

    // It fails once more: the reply and the button stay.
    const again = chatPane.getByRole('status').getByRole('button', { name: 'Try again' })
    const before = loads
    await again.click()
    await expect.poll(() => loads).toBe(before + 1)
    await expect(again).toBeVisible()
    await expect(reply).toBeVisible()
    if (SHOT_DIR) await page.screenshot({ path: join(SHOT_DIR, 'chat-not-loaded-live-reply.png') })

    await page.unroute(MESSAGES)
    const load = page.waitForRequest(MESSAGES)
    await again.click()
    // It asks for the newest messages, not only for those since the reply.
    expect((await load).url()).not.toContain('from=')
    await expect(chatPane.getByText('Acknowledged: Loading turn.')).toBeAttached({ timeout: 10_000 })
    await expect(again).toHaveCount(0)
    // The reader is still at the end, where the reply is.
    await expect(reply).toHaveCount(1)
    await expect(reply).toBeInViewport()
    await expect(composer).toHaveValue('Typed while it failed')
    await composer.fill('')
  })

  // Until a load says so, nobody knows that the chat has no message from outside.
  test('loads no image of a live reply before its messages came', async () => {
    const image = 'https://images.example/chart.svg'
    let asked = 0
    await page.route(image, (route) => {
      asked++
      return route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"/>' })
    })
    await page.route(MESSAGES, (route) =>
      route.request().method() === 'GET' ? route.fulfill({ status: 500, body: '' }) : route.continue(),
    )
    await page.reload()
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(chatPane.getByText('This conversation did not load')).toBeVisible({ timeout: 10_000 })
    await chatPane.getByRole('textbox', { name: 'Message Polvo' }).fill(`![Chart](${image})`)
    await chatPane.getByRole('button', { name: 'Send message' }).click()
    await expect(chatPane.getByRole('link', { name: image })).toBeVisible({ timeout: 10_000 })
    expect(asked).toBe(0)

    await page.unroute(MESSAGES)
    await page.reload()
    await expect(chatPane.getByRole('img', { name: 'Chart' })).toBeVisible({ timeout: 10_000 })
    expect(asked).toBe(1)
  })
})
