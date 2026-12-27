import { expect, test, type Locator, type Page } from '@playwright/test'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

const pages = ['Overview', 'Workspace', 'Tasks', 'Wiki', 'Automations', 'Settings']

// The strip and the bar have one name for screen readers, and a window has one of the two.
const nav = (page: Page) => page.locator('nav.dock')
const bottomBar = (page: Page) => page.locator('nav.phone-nav')
const names = (list: Locator) =>
  list
    .getByRole('button')
    .evaluateAll((buttons) => buttons.map((button) => button.getAttribute('aria-label')))
const goTo = (page: Page, name: string) => nav(page).getByRole('button', { name, exact: true }).click()
const files = (page: Page) => page.locator('aside.explorer')

test.describe.serial('The left strip, the bottom bar of a phone and the sidebars', () => {
  let polvo: Polvo
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4232, 40)
    page = await (await browser.newContext({ viewport: { width: 1300, height: 900 } })).newPage()
    await signIn(page, polvo)
    await skipOnboarding(page)
    await expect(page.getByRole('region', { name: 'Chat with Polvo' })).toBeVisible({ timeout: 10_000 })
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  test('the strip leads to the Wiki page, and the files panel stays in Workspace', async () => {
    expect(await names(nav(page))).toEqual(['Search', ...pages])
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

  test('the files sidebar goes into folders and back up, as a list or a grid', async () => {
    await goTo(page, 'Workspace')
    const button = (name: string) => files(page).getByRole('button', { name, exact: true })
    const entries = files(page).locator('.tree-open, .file-tile')
    const place = files(page).locator('.folder-bar')
    await expect(place).toHaveText('All files')
    await expect(button('Up')).toBeDisabled()
    const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    for (const path of ['Plans.md', 'team/People.md']) {
      const written = await page.request.post(`${polvo.url}/api/v1/spaces/${spaces[0].id}/file`, {
        headers: { Origin: polvo.url },
        data: { root: 'wiki', path, text: '# A note\n' },
      })
      expect(written.ok(), await written.text()).toBe(true)
    }
    // A file that comes while a folder is open moves its rows.
    await expect.poll(async () => JSON.stringify(await (await page.request.get(`${polvo.url}/api/v1/spaces/${spaces[0].id}/files`)).json())).toContain('team/People.md')

    // A double click goes into one folder, not into the next one that takes its place.
    await entries.first().dblclick()
    await expect(place).toHaveText('Agents')
    await button('Up').click()

    await button('Wiki').click()
    await expect(place).toHaveText('Wiki')
    await expect(entries.first()).toBeFocused()
    await button('Up').click()
    await expect(place).toHaveText('All files')
    await expect(button('Up')).toBeDisabled()
    await expect(button('Wiki')).toBeFocused()

    await page.keyboard.press('Enter')
    await expect(entries.first()).toBeFocused()
    await button('Show as grid').click()
    await expect(button('Show as list')).toBeFocused()
    const tile = button('Plans.md')
    await tile.click()
    await expect(page.getByRole('region', { name: 'Plans.md', exact: true })).toBeVisible()
    await expect(tile).toHaveClass(/chosen/)
    await expect(place).toHaveText('Wiki')

    await page.reload()
    await expect(tile).toHaveClass(/file-tile/)
    await expect(place).toHaveText('Wiki')
    const scroll = files(page).locator('.side-scroll')
    expect(await scroll.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true)

    await button('Up').click()
    await button('Show as list').click()
    await button('Collapse Wiki').click()
    await expect(button('Plans.md')).toHaveCount(0)
    await button('Expand Wiki').click()
    await expect(button('Plans.md')).toBeVisible()
    await expect(place).toHaveText('All files')
  })

  test('on a phone the bottom bar holds every button of the strip, each big enough for a thumb', async () => {
    for (const width of [320, 390]) {
      await page.setViewportSize({ width, height: 844 })
      await expect(nav(page)).toHaveCount(0)
      await expect(bottomBar(page)).toHaveAccessibleName('Main')
      expect(await names(bottomBar(page))).toEqual(['Search', ...pages])
      for (const button of await bottomBar(page).getByRole('button').all()) {
        const box = (await button.boundingBox())!
        expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(44)
        expect(box.x).toBeGreaterThanOrEqual(0)
        expect(box.x + box.width).toBeLessThanOrEqual(width)
      }
    }
    await bottomBar(page).getByRole('button', { name: 'Search' }).click()
    await expect(page.getByRole('combobox', { name: 'Find anything' })).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(bottomBar(page).getByRole('button', { name: 'Search' })).toBeFocused()
    for (const name of pages) {
      const button = bottomBar(page).getByRole('button', { name, exact: true })
      await button.click()
      await expect(button).toHaveAttribute('aria-current', 'page')
      expect(
        await page.evaluate(
          () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
        ),
      ).toBe(false)
    }
  })

  test('on a phone the drawer holds the agents alone, at its full width, on every page', async () => {
    const drawer = page.locator('.nav')
    const agents = page.locator('aside.roster')
    for (const name of pages) {
      await bottomBar(page).getByRole('button', { name, exact: true }).click()
      await page.getByRole('button', { name: 'Show agents' }).click()
      await expect(agents).toBeVisible()
      await expect(nav(page)).toHaveCount(0)
      const [outer, inner] = [(await drawer.boundingBox())!, (await agents.boundingBox())!]
      // Up to the drawer's own line.
      expect(outer.width - inner.width).toBeLessThanOrEqual(1)
      await expect(agents.getByTitle('Switch space')).toBeVisible()
      await shots(page, `phone-drawer-${name}`)
      await page.keyboard.press('Escape')
      await expect(agents).toBeHidden()
      await expect(page.getByRole('button', { name: 'Show agents' })).toBeFocused()
    }
  })

  test('on a phone the round button of a list stays clear of the bottom bar', async () => {
    await bottomBar(page).getByRole('button', { name: 'Wiki' }).click()
    const add = page.getByRole('button', { name: 'New note' })
    await expect(add).toHaveCount(1)
    const box = (await add.boundingBox())!
    // Low on the page, and clear of the pages under it.
    expect(box.y).toBeGreaterThan(600)
    const under = (await bottomBar(page).boundingBox())!
    expect(box.y + box.height).toBeLessThan(under.y)
    expect(box.width).toBe(56)
  })
})
