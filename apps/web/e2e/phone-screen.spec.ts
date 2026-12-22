import { expect, test } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } })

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
  await expect(pages.getByRole('button')).toHaveCount(5)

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

test('the pages under the thumb open, and the header stays at the top', async ({ page }) => {
  const pages = page.getByRole('navigation', { name: 'Pages' })
  for (const name of ['Overview', 'Tasks', 'Wiki', 'Settings', 'Workspace']) {
    const button = pages.getByRole('button', { name, exact: true })
    await button.tap()
    await expect(button).toHaveAttribute('aria-current', 'page')
    expect((await page.getByRole('button', { name: 'Open menu' }).boundingBox())!.y).toBeLessThan(10)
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
