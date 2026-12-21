import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, startPolvo, useFriendly, type Polvo } from './polvo'

const technical = ['Search', 'Overview', 'Workspace', 'Settings']
const friendly = ['Search', 'Overview', 'Chats', 'Agents', 'Skills', 'Projects', 'Wiki', 'Settings']
const pages = ['Agents', 'Skills', 'Projects', 'Wiki']

const nav = (page: Page) => page.getByRole('navigation', { name: 'Main' })
const strip = (page: Page) =>
  nav(page)
    .getByRole('button')
    .evaluateAll((buttons) => buttons.map((button) => button.getAttribute('aria-label')))
const goTo = (page: Page, name: string) => nav(page).getByRole('button', { name, exact: true }).click()
const files = (page: Page) => page.locator('aside.explorer')

test.describe.serial('Technical and friendly layout', () => {
  let polvo: Polvo
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4232, 40, '--dev-space', 's1')
    page = await (await browser.newContext({ viewport: { width: 1300, height: 900 } })).newPage()
    await signIn(page, polvo)
    await expect(page.getByRole('region', { name: 'Chat with Polvo' })).toBeVisible({ timeout: 10_000 })
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  test('technical is the default, and Appearance switches to friendly and back without losing anything', async () => {
    expect(await strip(page)).toEqual(technical)
    const grip = (await page.locator('.side-grip.right').boundingBox())!
    await page.mouse.move(grip.x, 400)
    await page.mouse.down()
    await page.mouse.move(grip.x - 50, 400)
    await page.mouse.up()
    const width = (await files(page).boundingBox())!.width
    expect(width).toBeGreaterThan(280)
    const tabs = await page.locator('.pw-tab').allTextContents()

    await goTo(page, 'Settings')
    await page.getByRole('button', { name: 'Appearance', exact: true }).click()
    const card = (name: string) => page.getByRole('button', { name: new RegExp(`^${name}`) })
    await expect(card('Technical')).toHaveAttribute('aria-pressed', 'true')
    await shots(page, 'appearance')
    await card('Friendly').click()
    await expect(card('Friendly')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByRole('heading', { name: 'Appearance' })).toBeVisible()
    expect(await strip(page)).toEqual(friendly)

    await page.reload()
    await expect(nav(page).getByRole('button', { name: 'Chats' })).toHaveAttribute('aria-current', 'page')
    await expect(page).toHaveTitle(/^Chats · /)
    expect(await strip(page)).toEqual(friendly)
    await expect(files(page)).toHaveCount(0)
    await expect(page.locator('.side-grip.right')).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Show files' })).toHaveCount(0)
    expect(await page.locator('.pw-tab').allTextContents()).toEqual(tabs)

    await goTo(page, 'Settings')
    await page.getByRole('button', { name: 'Appearance', exact: true }).click()
    await card('Technical').click()
    expect(await strip(page)).toEqual(technical)
    await goTo(page, 'Workspace')
    expect((await files(page).boundingBox())!.width).toBe(width)
  })

  test('friendly keeps no second way to the things that have a page', async () => {
    await useFriendly(page)
    await goTo(page, 'Settings')
    const sections = page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button')
    await expect(sections).toHaveText(['Space', 'Credentials', 'Appearance', 'Account'])
    await expect(page.getByRole('heading', { name: 'Version history' })).toBeVisible()
    await expect(page.getByRole('heading', { name: 'Projects' })).toHaveCount(0)
    await expect(page.getByText('Open History on the Wiki page')).toBeVisible()

    await goTo(page, 'Chats')
    await page.getByRole('button', { name: /^Close / }).first().click()
    await expect(page.getByRole('heading', { name: 'Who do you need?' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Or browse your files' })).toHaveCount(0)
    await page.getByRole('button', { name: 'Open chat with Polvo' }).click()
  })

  test('links to an agent and to the credentials know the layout', async () => {
    await page.getByRole('button', { name: 'Actions for Polvo' }).click()
    await page.getByRole('button', { name: 'Edit Polvo' }).click()
    await expect(nav(page).getByRole('button', { name: 'Agents' })).toHaveAttribute('aria-current', 'page')

    await goTo(page, 'Chats')
    await page.getByTitle('Connect a model in Settings › Credentials').click()
    await expect(page.getByRole('heading', { name: 'Credentials', exact: true })).toBeVisible()
  })

  for (const theme of ['light', 'dark'] as const) {
    test(`the list and the detail of each page share one header row (${theme})`, async () => {
      await page.evaluate((value) => (document.documentElement.dataset.theme = value), theme)
      for (const name of pages) {
        await goTo(page, name)
        const list = (await page.locator('.side-list .bar').boundingBox())!
        const detail = (await page.locator('.side-page-main .bar').first().boundingBox())!
        expect(Math.abs(detail.y - list.y)).toBeLessThanOrEqual(1)
        expect(Math.abs(detail.height - list.height)).toBeLessThanOrEqual(1)
        await expect(page.getByTitle('Switch space')).toHaveCount(1)
      }
    })
  }

  test('on a phone the menu holds the pages, and choosing one closes it', async () => {
    await page.setViewportSize({ width: 390, height: 844 })
    for (const name of pages) {
      await page.getByRole('button', { name: 'Open menu' }).click()
      expect(await strip(page)).toEqual(friendly)
      await goTo(page, name)
      await expect(nav(page)).toHaveCount(0)
      expect(
        await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth),
      ).toBe(false)
    }

    // On a low window the strip scrolls instead of squeezing its buttons.
    await page.setViewportSize({ width: 667, height: 375 })
    await page.getByRole('button', { name: 'Open menu' }).click()
    const settings = nav(page).getByRole('button', { name: 'Settings' })
    await settings.click()
    await expect(page.getByRole('navigation', { name: 'Settings sections' })).toBeVisible()
  })
})
