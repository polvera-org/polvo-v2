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
    // One fault, one message.
    await expect(chatPane.getByRole('alert')).toHaveCount(0)
    if (SHOT_DIR) await page.screenshot({ path: join(SHOT_DIR, 'chat-not-loaded.png') })

    // What was typed meanwhile stays: the page is not loaded again, only the chat.
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    await composer.fill('Typed while it failed')
    // By keyboard, the focus comes back to the button when it fails again, and goes to the chat when it loads.
    const again = chatPane.getByRole('button', { name: 'Try again' })
    await again.press('Enter')
    await expect(again).toHaveCount(0)
    await expect(again).toBeFocused()
    await page.unroute(MESSAGES)
    await again.press('Enter')
    const newest = chatPane.locator('[data-message]').last()
    await expect(newest).toBeFocused()
    await expect(newest).toHaveCSS('outline-style', 'solid')
    await expect(composer).toHaveValue('Typed while it failed')
    await expect(chatPane.getByText('Acknowledged: Loading turn.')).toBeVisible({ timeout: 10_000 })
  })

  test('offers to try again until a load works, also after a live reply', async () => {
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
    // It has no context line for the pill to lie on, and the pill still covers nothing.
    const under = (await chatPane.locator('.pv-status').boundingBox())!
    const date = (await chatPane.locator('.pv-content-date').first().boundingBox())!
    expect(under.y + under.height).toBeLessThanOrEqual(date.y)

    // It fails once more: the reply and the button stay.
    const again = chatPane.getByRole('status').getByRole('button', { name: 'Try again' })
    const before = loads
    await again.press('Enter')
    // It says for a moment that it tries, although the answer is there at once. The focus stays with the pill.
    const trying = chatPane.getByRole('status').getByText('Loading the conversation…')
    await expect(trying).toBeFocused()
    await expect(again).toBeFocused()
    expect(loads).toBe(before + 1)
    await expect(reply).toBeVisible()
    await expect(chatPane.getByRole('alert')).toHaveCount(0)
    if (SHOT_DIR) await page.screenshot({ path: join(SHOT_DIR, 'chat-not-loaded-live-reply.png') })

    await page.unroute(MESSAGES)
    const load = page.waitForRequest(MESSAGES)
    await again.press('Enter')
    // It asks for the newest messages, not only for those since the reply.
    expect((await load).url()).not.toContain('from=')
    await expect(chatPane.getByText('Acknowledged: Loading turn.')).toBeAttached({ timeout: 10_000 })
    await expect(again).toHaveCount(0)
    // The reader is still at the end, where the reply is.
    await expect(reply).toHaveCount(1)
    await expect(reply).toBeInViewport()
    await expect(composer).toHaveValue('Typed while it failed')
    // Tab goes on from the end, so the reader stays there.
    await expect(chatPane.locator('[data-message]').last()).toBeFocused()
    await page.keyboard.press('Tab')
    await expect(reply).toBeInViewport()
    await composer.fill('')
  })

  test('keeps the message on screen where it is when the chat loads', async () => {
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    const scroll = chatPane.locator('.pv-content-scroll')
    await page.route(MESSAGES, (route) =>
      route.request().method() === 'GET' ? route.fulfill({ status: 500, body: '' }) : route.continue(),
    )
    await page.reload()
    await expect(chatPane.getByText('This conversation did not load')).toBeVisible({ timeout: 10_000 })
    await composer.fill(`First live turn\n\n${'A line\n\n'.repeat(30)}`)
    await composer.press('Enter')
    await expect(chatPane.getByText('Acknowledged: First live turn')).toBeVisible({ timeout: 10_000 })
    await expect(chatPane.getByRole('button', { name: 'Stop run' })).toHaveCount(0)

    // The answer to the send is in too, so that only the load can move the chat from here.
    await expect(composer).toHaveValue('')

    // At the very top the browser itself does not keep the place.
    await scroll.evaluate((box) => (box.scrollTop = 0))
    const first = chatPane.locator('.pv-content-user').filter({ hasText: 'First live turn' })
    await expect(first).toBeInViewport()
    const place = (await first.boundingBox())!.y
    await page.unroute(MESSAGES)
    await chatPane.getByRole('button', { name: 'Try again' }).click()
    await expect(chatPane.getByText('Acknowledged: Loading turn.')).toBeAttached({ timeout: 10_000 })
    expect(Math.abs((await first.boundingBox())!.y - place)).toBeLessThan(2)
  })

  test('does not move a reader who scrolled up when the answer to a send comes late', async () => {
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    const scroll = chatPane.locator('.pv-content-scroll')
    await page.route(MESSAGES, (route) =>
      route.request().method() === 'GET' ? route.fulfill({ status: 500, body: '' }) : route.continue(),
    )
    let answer = () => {}
    const held = new Promise<void>((resolve) => (answer = resolve))
    // The server takes the message at once, and only its answer is late.
    await page.route('**/commands', async (route) => {
      const response = await route.fetch()
      await held
      await route.fulfill({ response })
    })
    await page.reload()
    await expect(chatPane.getByText('This conversation did not load')).toBeVisible({ timeout: 10_000 })
    await composer.fill(`Late turn\n\n${'A line\n\n'.repeat(30)}`)
    await composer.press('Enter')
    await expect(chatPane.getByText('Acknowledged: Late turn')).toBeVisible({ timeout: 10_000 })
    await expect(chatPane.getByRole('button', { name: 'Stop run' })).toHaveCount(0)

    // Two frames, so that the page has heard of the scroll.
    const frames = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
    await scroll.evaluate((box) => (box.scrollTop = 0))
    await frames()
    answer()
    await expect(composer).toHaveValue('')
    await frames()
    expect(await scroll.evaluate((box) => box.scrollTop)).toBe(0)
    await page.unrouteAll()
  })

  test('says that a chat that had loaded loads again, and still why a message was not sent', async () => {
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    const pill = chatPane.getByRole('status').first()
    const again = pill.getByRole('button', { name: 'Try again' })
    await page.addInitScript(() => {
      window.EventSource = class extends EventSource {
        constructor(url: string | URL, init?: EventSourceInit) {
          super(url, init)
          window.addEventListener('break-stream', () => this.dispatchEvent(new Event('error')), { once: true })
        }
      }
    })
    await page.reload()
    await expect(chatPane).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
    const first = chatPane.locator('[data-message]').first()
    await chatPane.locator('.pv-content-scroll').evaluate((box) => (box.scrollTop = 0))
    const place = (await first.boundingBox())!.y
    let hold = Promise.resolve()
    await page.route(MESSAGES, async (route) => {
      if (route.request().method() !== 'GET') return route.fulfill({ status: 500, body: '' })
      await hold
      return route.fulfill({ status: 500, body: '' })
    })

    // The stream breaks off, and the load after it fails.
    await page.evaluate(() => window.dispatchEvent(new Event('break-stream')))
    await expect(pill).toHaveText('Reconnecting…')
    await expect(pill).toHaveText('Some messages did not loadTry again', { timeout: 10_000 })
    await expect(chatPane.getByRole('alert')).toHaveCount(0)
    // The pill moves nothing and covers no message.
    await chatPane.locator('.pv-content-scroll').evaluate((box) => (box.scrollTop = 0))
    expect((await first.boundingBox())!.y).toBe(place)
    const over = (await pill.boundingBox())!
    expect(over.y + over.height).toBeLessThan(place)

    // The pill says nothing of a message that was not sent, so that has its own words, also after a retry.
    await page.route('**/commands', (route) => route.fulfill({ status: 500, body: '' }))
    await composer.fill('Not sent')
    await composer.press('Enter')
    await expect(chatPane.getByRole('alert')).toContainText('HTTP 500')
    // The reader had scrolled up, and nothing was sent: the error brings them nowhere.
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
    expect(await chatPane.locator('.pv-content-scroll').evaluate((box) => box.scrollTop)).toBe(0)
    let fail = () => {}
    hold = new Promise<void>((resolve) => (fail = resolve))
    await again.click()
    await expect(pill).toHaveText('Loading the conversation…')
    fail()
    await expect(again).toBeVisible()
    await expect(chatPane.getByRole('alert')).toHaveCount(1)
    await expect(composer).toHaveValue('Not sent')

    await page.unrouteAll()
    await again.click()
    await expect(chatPane).toHaveAttribute('data-status', 'connected')
    await expect(again).toHaveCount(0)
    await expect(composer).toHaveValue('Not sent')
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
