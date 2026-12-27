import { expect, test } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

// The engine of the iPhone, which moves the focus and shows the page in its own order.
test.use({ browserName: 'webkit', hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } })

let polvo: Polvo
test.beforeEach(async ({ page }) => {
  polvo = await startPolvo(4282, 20, '--dev-space', 's1')
  await signIn(page, polvo)
})
test.afterEach(async () => {
  await polvo?.stop()
})

test('the message box is one row until it is tapped, and stays open while it holds text', async ({ page }) => {
  const composer = page.locator('.pv-content-compose')
  const box = page.getByRole('textbox', { name: 'Message Polvo' })
  const pages = page.getByRole('navigation', { name: 'Pages' })
  const height = async () => (await composer.boundingBox())!.height
  await expect(box).toBeVisible()
  expect(await height()).toBeLessThan(60)
  await expect(pages.getByRole('button')).toHaveCount(7)

  await box.tap()
  await expect.poll(height).toBeGreaterThan(90)
  await expect(pages).toBeHidden()

  await box.fill('A draft')
  await box.blur()
  await expect(pages).toBeVisible()
  expect(await height()).toBeGreaterThan(90)
  await box.fill('')
  await box.blur()
  await expect.poll(height).toBeLessThan(60)
})

test('the model picker opens and closes in an open message box, and opens again after a pick', async ({ page }) => {
  const added = await page.request.post(`${polvo.url}/api/v1/credentials/providers`, {
    headers: { Origin: polvo.url },
    data: { provider: 'openrouter', alias: 'router', secret: 'made-up' },
  })
  expect(added.ok()).toBe(true)
  await page.reload()
  await page.getByRole('textbox', { name: 'Message Polvo' }).tap()
  const composer = page.locator('.pv-content-compose')
  const picker = composer.locator('.search-trigger')
  await picker.tap()
  const model = page.getByRole('option', { name: /openrouter\/auto/ })
  await expect(model).toBeVisible()
  expect((await composer.boundingBox())!.height).toBeGreaterThan(90)
  const saved = page.waitForRequest((request) => request.method() === 'PATCH')
  await model.tap()
  expect((await saved).postDataJSON()).toMatchObject({ model: 'openrouter/auto', use_default_model: false })
  await expect(model).toBeHidden()

  await picker.tap()
  await expect(model).toBeVisible()
  await picker.tap()
  await expect(model).toBeHidden()
  expect((await composer.boundingBox())!.height).toBeGreaterThan(90)
})

test('with the model picker open, a tap on Send, Attach or Stop does that and opens no page', async ({ page }) => {
  // A turn that is still running when Stop is tapped.
  await polvo.stop()
  polvo = await startPolvo(4282, 60_000, '--dev-space', 's1')
  await page.context().clearCookies()
  await page.goto('about:blank')
  await signIn(page, polvo)
  const added = await page.request.post(`${polvo.url}/api/v1/credentials/providers`, {
    headers: { Origin: polvo.url },
    data: { provider: 'openrouter', alias: 'router', secret: 'made-up' },
  })
  expect(added.ok()).toBe(true)
  await page.reload()
  const composer = page.locator('.pv-content-compose')
  const box = page.getByRole('textbox', { name: 'Message Polvo' })
  const options = page.getByRole('option')
  const openPicker = async () => {
    await composer.locator('.search-trigger').tap()
    await expect(options.first()).toBeVisible()
  }

  await box.tap()
  await openPicker()
  // With nothing to send the button is disabled, and `tap` would wait for it: a finger does not.
  const send = composer.getByRole('button', { name: 'Send message' })
  const place = (await send.boundingBox())!
  await page.touchscreen.tap(place.x + place.width / 2, place.y + place.height / 2)
  await expect(options.first()).toBeVisible()
  expect(await send.boundingBox()).toEqual(place)
  await composer.locator('.search-trigger').tap()
  await expect(options).toHaveCount(0)

  await box.fill('Hello')
  await openPicker()
  await send.tap()
  await expect(box).toHaveValue('')
  const stop = composer.getByRole('button', { name: 'Stop run' })
  await expect(stop).toBeVisible()
  await expect(options).toHaveCount(0)

  await box.tap()
  await openPicker()
  const chooser = page.waitForEvent('filechooser')
  await composer.getByRole('button', { name: 'Attach files' }).tap()
  await chooser
  await expect(options).toHaveCount(0)

  await box.tap()
  await openPicker()
  await stop.tap()
  await expect(stop).toHaveCount(0)
  await expect(options).toHaveCount(0)
})

test('the pages under the thumb open, and the header stays at the top', async ({ page }) => {
  const pages = page.getByRole('navigation', { name: 'Pages' })
  for (const name of ['Overview', 'Tasks', 'Wiki', 'Automations', 'Settings', 'Workspace']) {
    const button = pages.getByRole('button', { name, exact: true })
    await button.tap()
    await expect(button).toHaveAttribute('aria-current', 'page')
    const menu = (await page.getByRole('button', { name: 'Open menu' }).boundingBox())!
    expect(menu.y).toBeLessThan(10)
    if (name === 'Automations') {
      const title = (await page.getByRole('heading', { name }).boundingBox())!
      expect(title.y).toBeGreaterThan(menu.y + menu.height)
    }
  }
})

test('with the keyboard open the app takes the part of the screen that is left', async ({ page }) => {
  const app = page.locator('.app')
  // What iOS does: the page keeps its size, and the visible part is smaller and further down.
  const keyboard = (height: number, offsetTop: number) =>
    page.evaluate(
      ([height, offsetTop]) => {
        const view = window.visualViewport!
        Object.defineProperty(view, 'height', { value: height, configurable: true })
        Object.defineProperty(view, 'offsetTop', { value: offsetTop, configurable: true })
        view.dispatchEvent(new Event('resize'))
      },
      [height, offsetTop],
    )
  await expect(app).toBeVisible()
  await keyboard(500, 180)
  expect(await app.boundingBox()).toMatchObject({ y: 180, height: 500 })
  expect((await page.locator('.pw-bar').boundingBox())!.y).toBe(180)

  // iOS can leave a small offset behind when the keyboard closes.
  await keyboard(844, 24)
  expect(await app.boundingBox()).toMatchObject({ y: 0, height: 844 })
})
