import { expect, test, type Locator, type Page } from '@playwright/test'
import { shots, signIn, startPolvo, type Polvo } from './polvo'

const pages = ['Overview', 'Workspace', 'Wiki', 'Settings']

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

test.describe.serial('The left strip, the phone menu and the sidebars', () => {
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

  test('the strip leads to the Wiki page, and the files panel stays in Workspace', async () => {
    expect(await strip(page)).toEqual(['Search', ...pages])
    await goTo(page, 'Wiki')
    await expect(page.getByRole('complementary', { name: 'Notes' })).toBeVisible()
    await expect(files(page)).toBeHidden()
    await expect(page).toHaveTitle(/^Wiki · /)
    await shots(page, 'wiki')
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

  test('links to an agent and to the credentials open their settings', async () => {
    await page.getByRole('button', { name: 'Actions for Polvo' }).click()
    await page.getByRole('button', { name: 'Edit Polvo' }).click()
    await expect(page.getByRole('heading', { name: 'Agents', exact: true })).toBeVisible()
    await expect(page.locator('.agent-picks .chosen')).toHaveText(/^polvo/i)

    await goTo(page, 'Workspace')
    await page.getByTitle('Connect a model in Settings › Credentials').click()
    await expect(page.getByRole('heading', { name: 'Credentials', exact: true })).toBeVisible()
  })

  for (const theme of ['light', 'dark'] as const) {
    test(`the notes and the graph share one header row (${theme})`, async () => {
      await page.evaluate((value) => (document.documentElement.dataset.theme = value), theme)
      await goTo(page, 'Wiki')
      const list = (await page.locator('.side-list .bar').boundingBox())!
      const detail = (await page.locator('.side-page-main .bar').first().boundingBox())!
      expect(Math.abs(detail.y - list.y)).toBeLessThanOrEqual(1)
      expect(Math.abs(detail.height - list.height)).toBeLessThanOrEqual(1)
      await expect(page.getByTitle('Switch space')).toHaveCount(1)
    })
  }

  test('every sidebar can be resized, within its limits, and keeps its width', async () => {
    const width = async (edge: Locator) => (await edge.locator('..').boundingBox())!.width
    for (const [name, label] of [
      ['Workspace', 'agents'],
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
      expect(await strip(page)).toEqual(['Search', ...pages])
      await goTo(page, name)
      await expect(nav(page)).toHaveCount(0)
      expect(
        await page.evaluate(
          () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
        ),
      ).toBe(false)
    }

    await goToFromMenu(page, 'Wiki')
    const add = page.getByRole('button', { name: 'New note' })
    await expect(add).toHaveCount(1)
    const box = (await add.boundingBox())!
    // Low on the page, and clear of the pages under it.
    expect(box.y).toBeGreaterThan(600)
    const under = (await page.getByRole('navigation', { name: 'Pages' }).boundingBox())!
    expect(box.y + box.height).toBeLessThan(under.y)
    expect(box.width).toBe(56)

    // On a low window the strip scrolls instead of squeezing its buttons.
    await page.setViewportSize({ width: 667, height: 375 })
    await page.getByRole('button', { name: 'Open menu' }).click()
    const settings = nav(page).getByRole('button', { name: 'Settings' })
    await settings.click()
    await expect(page.getByRole('navigation', { name: 'Settings sections' })).toBeVisible()
  })
})
