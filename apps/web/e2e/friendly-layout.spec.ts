import { expect, test, type Locator, type Page } from '@playwright/test'
import { shots, signIn, startPolvo, useFriendly, type Polvo } from './polvo'

const technical = ['Search', 'Overview', 'Workspace', 'Wiki', 'Settings']
const friendly = ['Search', 'Overview', 'Chats', 'Skills', 'Projects', 'Wiki', 'Settings']
const pages = ['Skills', 'Projects', 'Wiki']

const nav = (page: Page) => page.getByRole('navigation', { name: 'Main' })
const strip = (page: Page) =>
  nav(page)
    .getByRole('button')
    .evaluateAll((buttons) => buttons.map((button) => button.getAttribute('aria-label')))
const goTo = (page: Page, name: string) => nav(page).getByRole('button', { name, exact: true }).click()
const goToFromMenu = async (page: Page, name: string) => {
  await page.getByRole('button', { name: 'Open menu' }).click()
  await expect(nav(page).getByText(name)).toBeVisible()
  await goTo(page, name)
}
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
    const grip = (await page.getByRole('separator', { name: 'Resize files' }).boundingBox())!
    await page.mouse.move(grip.x + 3, 400)
    await page.mouse.down()
    await page.mouse.move(grip.x - 47, 400)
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

    // Another device has it too: nothing of the choice is in this browser.
    expect(await page.evaluate(() => Object.keys(localStorage))).not.toContain('pv2.layout')
    await page.reload()
    await expect(nav(page).getByRole('button', { name: 'Chats' })).toHaveAttribute('aria-current', 'page')
    await expect(page).toHaveTitle(/^Chats · /)
    expect(await strip(page)).toEqual(friendly)
    await expect(files(page)).toHaveCount(0)
    await expect(page.getByRole('separator', { name: 'Resize files' })).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Show files' })).toHaveCount(0)
    expect(await page.locator('.pw-tab').allTextContents()).toEqual(tabs)

    await goTo(page, 'Settings')
    await page.getByRole('button', { name: 'Appearance', exact: true }).click()
    await card('Technical').click()
    await expect(card('Technical')).toHaveAttribute('aria-pressed', 'true')
    expect(await strip(page)).toEqual(technical)
    await goTo(page, 'Workspace')
    expect((await files(page).boundingBox())!.width).toBe(width)
  })

  test('technical has the Wiki page too, and keeps its files panel beside the chats', async () => {
    await goTo(page, 'Wiki')
    await expect(page.getByRole('complementary', { name: 'Notes' })).toBeVisible()
    await expect(files(page)).toBeHidden()
    await expect(page).toHaveTitle(/^Wiki · /)
    await shots(page, 'wiki-technical')
    await goTo(page, 'Workspace')
    await expect(files(page)).toBeVisible()
  })

  test('a tooltip names each icon of the strip', async () => {
    for (const name of ['Overview', 'Settings']) {
      const icon = nav(page).getByRole('button', { name, exact: true })
      const tip = icon.getByText(name)
      await expect(tip).toBeHidden()
      await icon.hover()
      await expect(tip).toBeVisible()
      const [a, b] = [(await icon.boundingBox())!, (await tip.boundingBox())!]
      expect(b.x).toBeGreaterThan(a.x + a.width)
      expect(Math.abs(b.y + b.height / 2 - a.y - a.height / 2)).toBeLessThan(2)
    }
    await page.mouse.move(600, 400)
  })

  test('friendly keeps no second way to the things that have a page', async () => {
    await useFriendly(page)
    await goTo(page, 'Settings')
    const sections = page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button')
    await expect(sections).toHaveText(['Space', 'Agents', 'Credentials', 'Appearance', 'Account'])
    await expect(page.getByRole('heading', { name: 'Version history' })).toBeVisible()
    await expect(page.getByRole('heading', { name: 'Projects' })).toHaveCount(0)
    await expect(page.getByText('Open History on the Wiki page')).toBeVisible()

    await goTo(page, 'Chats')
    await page
      .getByRole('button', { name: /^Close / })
      .first()
      .click()
    await expect(page.getByRole('heading', { name: 'Who do you need?' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Or browse your files' })).toHaveCount(0)
    await page.getByRole('button', { name: 'Open chat with Polvo' }).click()
  })

  test('links to an agent and to the credentials open their settings', async () => {
    await page.getByRole('button', { name: 'Actions for Polvo' }).click()
    await page.getByRole('button', { name: 'Edit Polvo' }).click()
    await expect(page.getByRole('heading', { name: 'Agents', exact: true })).toBeVisible()
    await expect(page.locator('.agent-picks .chosen')).toHaveText(/^polvo/i)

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

  test('every sidebar can be resized, within its limits, and keeps its width', async () => {
    const width = async (edge: Locator) => (await edge.locator('..').boundingBox())!.width
    for (const [name, label] of [
      ['Chats', 'agents'],
      ['Skills', 'skills'],
      ['Projects', 'projects'],
      ['Wiki', 'notes'],
      ['Settings', 'settings'],
    ]) {
      await goTo(page, name)
      const edge = page.getByRole('separator', { name: `Resize ${label}` })
      const before = await width(edge)
      const { x } = (await edge.boundingBox())!
      await page.mouse.move(x + 3, 400)
      await page.mouse.down()
      await page.mouse.move(x + 43, 400)
      expect(await width(edge)).toBe(before + 40)
      await page.mouse.move(0, 400)
      expect(await width(edge)).toBe(Number(await edge.getAttribute('aria-valuemin')))
      await page.mouse.up()
      await edge.press('ArrowRight')
      const narrow = await width(edge)
      await goTo(page, 'Overview')
      await goTo(page, name)
      expect(await width(edge)).toBe(narrow)
      await edge.dblclick()
      expect(await width(edge)).toBe(before)
    }
  })

  test('on a phone the menu holds the pages, and choosing one closes it', async () => {
    await page.setViewportSize({ width: 390, height: 844 })
    for (const name of pages) {
      await page.getByRole('button', { name: 'Open menu' }).click()
      expect(await strip(page)).toEqual(friendly)
      await goTo(page, name)
      await expect(nav(page)).toHaveCount(0)
      expect(
        await page.evaluate(
          () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
        ),
      ).toBe(false)
    }

    await goToFromMenu(page, 'Skills')
    const add = page.getByRole('button', { name: 'New skill' })
    await expect(add).toHaveCount(1)
    const box = (await add.boundingBox())!
    expect(box.y).toBeGreaterThan(700)
    expect(box.width).toBe(56)

    // On a low window the strip scrolls instead of squeezing its buttons.
    await page.setViewportSize({ width: 667, height: 375 })
    await page.getByRole('button', { name: 'Open menu' }).click()
    const settings = nav(page).getByRole('button', { name: 'Settings' })
    await settings.click()
    await expect(page.getByRole('navigation', { name: 'Settings sections' })).toBeVisible()
  })
})
