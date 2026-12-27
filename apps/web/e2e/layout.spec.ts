import { expect, test, type Locator, type Page } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

const setTheme = (page: Page, theme: 'light' | 'dark') =>
  page.evaluate((value) => (document.documentElement.dataset.theme = value), theme)
const nav = (page: Page) => page.getByRole('navigation', { name: 'Main' })
const overflows = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth)

test.describe.serial('One header row, quiet panes, a menu on phones', () => {
  let polvo: Polvo
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4231, 40, '--dev-space', 's1')
    page = await (await browser.newContext({ viewport: { width: 1440, height: 900 } })).newPage()
    await signIn(page, polvo)
    await expect(page.getByRole('region', { name: 'Chat with Polvo' })).toHaveAttribute(
      'data-status',
      'connected',
      { timeout: 10_000 },
    )
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  for (const theme of ['light', 'dark'] as const) {
    test(`the sidebar, the tabs and the files share one header row (${theme})`, async () => {
      await page.setViewportSize({ width: 1440, height: 900 })
      await setTheme(page, theme)
      const rows = [
        page.locator('aside.roster .bar'),
        page.locator('.pw-bar'),
        page.locator('aside.explorer .bar'),
      ]
      const [sidebar, ...others] = await Promise.all(rows.map((row) => box(row)))
      for (const other of others) {
        expect(Math.abs(other.y - sidebar.y)).toBeLessThanOrEqual(1)
        expect(Math.abs(other.y + other.height - (sidebar.y + sidebar.height))).toBeLessThanOrEqual(1)
      }
      await expect(page.locator('.app-top')).toHaveCount(0)
    })
  }

  test('a single pane has no header, two panes get one each with only a close button', async () => {
    const handles = page.locator('.pw-handle')
    await expect(handles).toHaveCount(0)

    await page.getByRole('button', { name: 'Tab actions and groups' }).click()
    await page.getByRole('menuitem', { name: 'Split right' }).click()
    await expect(handles).toHaveCount(2)
    for (const handle of await handles.all()) {
      await expect(handle.getByRole('button')).toHaveCount(1)
      await expect(handle.getByRole('button', { name: 'Close pane' })).toBeVisible()
    }
    await expect(page.getByRole('button', { name: /^Split (right|down)$/ })).toHaveCount(0)

    await handles.last().getByRole('button', { name: 'Close pane' }).click()
    await expect(handles).toHaveCount(0)
  })

  test('a split asks who or what to open beside, and leaves no trace when closed', async () => {
    const handles = page.locator('.pw-handle')
    const team = page.getByRole('region', { name: 'Your team' })
    const splitRight = async () => {
      await page.getByRole('button', { name: 'Tab actions and groups' }).click()
      await page.getByRole('menuitem', { name: 'Split right' }).click()
      await expect(team).toBeVisible()
      await expect(handles).toHaveCount(2)
    }

    await splitRight()
    await expect(team.getByRole('heading', { name: 'Who do you need?' })).toBeVisible()
    await expect(handles.last()).toContainText('New pane')
    await handles.last().getByRole('button', { name: 'Close pane' }).click()
    await expect(handles).toHaveCount(0)
    await expect(team).toHaveCount(0)
    await expect(page.getByRole('tab')).toHaveCount(1)

    await splitRight()
    // What the user opens from the sidebar goes into the pane that asked.
    await page.getByRole('button', { name: /^Main chat/ }).click()
    await expect(team).toHaveCount(0)
    await expect(handles).toHaveCount(2)
    await expect(page.getByRole('region', { name: /^Chat with/ })).toHaveCount(2)
    await expect(page.getByRole('tab')).toHaveCount(1)
    await handles.last().getByRole('button', { name: 'Close pane' }).click()
    await expect(handles).toHaveCount(0)
  })

  test('the sidebar and the files panel hide, stay hidden after a reload and come back', async () => {
    const hide = (name: string) => page.getByRole('button', { name, exact: true })
    for (const [hidden, shown] of [
      ['Hide agents', 'Show agents'],
      ['Hide files', 'Show files'],
    ]) {
      await hide(hidden).click()
      await expect(hide(hidden)).toHaveCount(0)
      await expect(hide(shown)).toBeFocused()
      await expect(hide(shown)).toHaveText(shown === 'Show files' ? 'Files' : 'Agents')
      await page.reload()
      await expect(hide(shown)).toBeVisible()
      await expect(hide(hidden)).toHaveCount(0)
      await hide(shown).click()
      await expect(hide(hidden)).toBeVisible()
      await expect(hide(shown)).toHaveCount(0)
    }
  })

  test('Overview and Settings keep the space switcher and the search', async () => {
    for (const destination of ['Overview', 'Settings']) {
      await nav(page).getByRole('button', { name: destination }).click()
      await expect(page.getByTitle('Switch space')).toBeVisible()
      await nav(page).getByRole('button', { name: 'Search' }).click()
      await expect(page.getByRole('combobox', { name: 'Find anything' })).toBeFocused()
      await page.keyboard.press('Escape')
      await expect(page.getByTestId('find-anything')).toHaveCount(0)
    }
    await nav(page).getByRole('button', { name: 'Workspace' }).click()
  })

  test('on a phone the menu holds the agents, and a button makes a tab only when none is open', async () => {
    await page.setViewportSize({ width: 390, height: 844 })
    await expect(page.getByRole('button', { name: 'Actions for Polvo' })).toBeHidden()
    await page.getByRole('button', { name: 'Show agents' }).click()
    await expect(page.getByRole('button', { name: 'Actions for Polvo' })).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.getByRole('button', { name: 'Actions for Polvo' })).toBeHidden()

    // With a chat open the floating button is not on the page, so it never covers the message box.
    await expect(page.getByRole('textbox', { name: 'Message Polvo' })).toBeVisible()
    await expect(page.locator('.pw-fab')).toHaveCount(0)

    await page.getByRole('button', { name: /^Close / }).first().click()
    await expect(page.locator('.pw-fab')).toBeVisible()
    await page.getByRole('button', { name: 'New tab' }).click()
    await expect(page.getByRole('menuitem', { name: 'Find anything' })).toBeVisible()
    await page.keyboard.press('Escape')

    await page.getByRole('button', { name: 'Open chat with Polvo' }).click()
    await expect(page.locator('.pw-fab')).toHaveCount(0)
    expect(await overflows(page)).toBe(false)
  })

  test('a saved layout with three panes loads on a wide window and on a phone, and is not rewritten', async () => {
    await page.setViewportSize({ width: 1440, height: 900 })
    const key = await page.evaluate(
      () => Object.keys(localStorage).find((k) => k.endsWith('polvo.workspace.v2'))!,
    )
    const saved = await page.evaluate((k) => {
      const layout = JSON.parse(localStorage.getItem(k)!)
      const { item } = layout.tabs[0].root
      const pane = (id: string) => ({ id, item: { ...item, thread: 'main' } })
      const root = {
        id: 'b1',
        vertical: false,
        ratio: 0.4,
        a: pane('p1'),
        b: { id: 'b2', vertical: true, ratio: 0.3, a: pane('p2'), b: pane('p3') },
      }
      const next = {
        active: 't1',
        folded: ['Later'],
        tabs: [
          { id: 't1', root, focus: 'p1', group: '', title: 'Three' },
          { id: 't2', root: pane('p4'), focus: 'p4', group: 'Later', title: '' },
        ],
      }
      localStorage.setItem(k, JSON.stringify(next))
      return next
    }, key)
    await page.reload()

    const handles = page.locator('.pw-handle')
    await expect(handles).toHaveCount(3)
    await expect(page.getByRole('tablist', { name: 'Panes of this tab' })).toHaveCount(0)

    await page.setViewportSize({ width: 390, height: 844 })
    const screens = page.getByRole('tablist', { name: 'Panes of this tab' }).getByRole('tab')
    await expect(screens).toHaveCount(2)
    await expect(handles).toHaveCount(2)
    await screens.last().click()
    await expect(handles).toHaveCount(1)
    await expect(screens.last()).toHaveAttribute('aria-selected', 'true')
    expect(await overflows(page)).toBe(false)

    // Unsent text waits while its chat is on the other screen.
    const message = page.getByRole('textbox', { name: 'Message Polvo' })
    await message.fill('a kept draft')
    await screens.first().click()
    await expect(handles).toHaveCount(2)
    await screens.last().click()
    await expect(message).toHaveValue('a kept draft')
    await message.fill('')

    // A low window shows one pane at a time.
    await page.setViewportSize({ width: 667, height: 375 })
    await expect(screens).toHaveCount(3)
    await expect(handles).toHaveCount(1)

    await page.setViewportSize({ width: 1440, height: 900 })
    await expect(handles).toHaveCount(3)
    const after = await page.evaluate((k) => JSON.parse(localStorage.getItem(k)!), key)
    expect(after.tabs[0].root).toEqual(saved.tabs[0].root)
    expect(after.tabs.map((t: { group: string }) => t.group)).toEqual(['', 'Later'])
    expect(after.folded).toEqual(['Later'])
  })

  test('the active tab keeps its close button in view', async () => {
    const active = page.locator('.pw-tab[data-active="true"]')
    const reachable = () =>
      active.getByRole('button', { name: /^Close / }).evaluate((el) => {
        const r = el.getBoundingClientRect()
        return el.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2))
      })
    for (let i = 0; i < 6; i++) {
      await page.getByRole('button', { name: 'Actions for Polvo' }).click({ timeout: 3000 })
      await page.getByRole('button', { name: 'Create new chat' }).click({ timeout: 3000 })
    }
    await expect.poll(reachable).toBe(true)
    await page.getByRole('button', { name: 'Tab actions and groups' }).click()
    await page.getByRole('menuitem', { name: 'Join with previous tab' }).click()
    await expect(page.getByRole('button', { name: 'Tab actions and groups' })).toBeFocused()
    await expect.poll(reachable).toBe(true)
    await page.setViewportSize({ width: 390, height: 844 })
    await expect.poll(reachable).toBe(true)
  })

  test('Escape closes the drawer from anywhere, and focus stays inside it', async () => {
    await page.getByRole('button', { name: 'Show agents' }).click()
    await page.locator('aside.roster .side-scroll').click({ position: { x: 20, y: 500 } })
    for (let i = 0; i < 12; i++) {
      await page.keyboard.press('Tab')
      expect(await page.evaluate(() => !!document.activeElement?.closest('.app-body'))).toBe(false)
    }
    await page.keyboard.press('Escape')
    await expect(page.locator('aside.roster')).toBeHidden()
  })
})

async function box(locator: Locator) {
  const found = await locator.boundingBox()
  if (!found) throw new Error('missing bounding box')
  return found
}
