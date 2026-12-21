import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, startPolvo, useFriendly, type Polvo } from './polvo'

const nav = (page: Page) => page.getByRole('navigation', { name: 'Main' })
const goTo = (page: Page, name: string) => nav(page).getByRole('button', { name, exact: true }).click()
const list = (page: Page) => page.getByRole('complementary', { name: 'Agents' })
const row = (page: Page, name: string) => list(page).getByRole('button', { name: new RegExp(`^${name}\\b`) })
const detail = (page: Page) => page.locator('.side-page-main')
const bar = (page: Page) => page.locator('.detail-bar')
const tabs = (page: Page) => page.locator('.pw-tab')

test.describe.serial('Agents page in the friendly layout', () => {
  let polvo: Polvo
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4233, 40)
    page = await (await browser.newContext({ viewport: { width: 1300, height: 900 } })).newPage()
    await signIn(page, polvo)
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { root_path: join(polvo.dataDir, 'my-space'), name: 'My space' },
    })
    expect(created.ok()).toBe(true)
    const space = (await created.json()).id
    for (const [name, role] of [
      ['Ayan', 'Engineer'],
      ['Nuva', 'Strategist'],
      ['Pixel', 'Designer'],
    ]) {
      const agent = await page.request.post(`${polvo.url}/api/v1/spaces/${space}/agents`, {
        headers: { Origin: polvo.url },
        data: { name, role, color: '#8058ef', soul: `You are ${name}.` },
      })
      expect(agent.ok()).toBe(true)
    }
    await page.reload()
    await expect(page.getByRole('region', { name: 'Chat with Polvo' })).toBeVisible({ timeout: 10_000 })
    await useFriendly(page)
    await goTo(page, 'Agents')
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  test('lists every agent, marks the main one and shows it first', async () => {
    await expect(list(page).locator('.side-row')).toHaveCount(4)
    await expect(row(page, 'Polvo')).toHaveAttribute('aria-description', 'Main agent')
    await expect(row(page, 'Ayan')).not.toHaveAttribute('aria-description', 'Main agent')
    await expect(row(page, 'Polvo')).toHaveAttribute('aria-current', 'true')
    await expect(bar(page)).toContainText('Polvo')
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Polvo')
    await expect(bar(page).getByRole('button', { name: /^Make .* the main agent/ })).toHaveCount(0)
    await shots(page, 'agents-main')
  })

  test('choosing another agent shows its editor, and a rename shows in the list', async () => {
    await row(page, 'Ayan').click()
    await expect(row(page, 'Ayan')).toHaveAttribute('aria-current', 'true')
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Ayan')
    await page.getByLabel('Name', { exact: true }).fill('Ayan Prime')
    await expect(page.getByText('Unsaved changes')).toBeVisible()
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(row(page, 'Ayan Prime')).toBeVisible()
    await expect(bar(page)).toContainText('Ayan Prime')
    await shots(page, 'agents-renamed')
  })

  test('unsaved edits are still there after another agent and another page, and Cancel drops them', async () => {
    const role = page.getByLabel('Role', { exact: true })
    const before = await role.inputValue()
    await role.fill('Half written')
    await row(page, 'Nuva').click()
    await expect(role).toHaveValue('Strategist')
    await expect(page.getByText('Unsaved changes')).toHaveCount(0)
    await goTo(page, 'Wiki')
    await goTo(page, 'Agents')
    await row(page, 'Ayan Prime').click()
    await expect(role).toHaveValue('Half written')
    await expect(page.getByText('Unsaved changes')).toBeVisible()
    await page.getByRole('button', { name: 'Cancel' }).click()
    await expect(role).toHaveValue(before)
    await row(page, 'Nuva').click()
    await row(page, 'Ayan Prime').click()
    await expect(role).toHaveValue(before)
  })

  test('shows the chats and the files of the agent, and a file opens in a tab', async () => {
    const files = detail(page).locator('.agent-files')
    await expect(detail(page).getByRole('heading', { name: 'Chats' })).toBeVisible()
    await expect(files.getByRole('button', { name: 'SOUL.md' })).toBeVisible()
    await expect(files.getByRole('button', { name: 'agent.yaml' })).toBeVisible()
    await files.getByRole('button', { name: 'SOUL.md' }).click()
    await expect(nav(page).getByRole('button', { name: 'Chats' })).toHaveAttribute('aria-current', 'page')
    await expect(tabs(page).filter({ hasText: 'SOUL.md' })).toHaveCount(1)
    await goTo(page, 'Agents')
    await expect(row(page, 'Ayan Prime')).toHaveAttribute('aria-current', 'true')
  })

  test('Chat opens the chat of the agent on Chats', async () => {
    await bar(page).getByRole('button', { name: 'Chat with Ayan Prime', exact: true }).click()
    await expect(nav(page).getByRole('button', { name: 'Chats' })).toHaveAttribute('aria-current', 'page')
    await expect(page.getByRole('region', { name: 'Chat with Ayan Prime' })).toBeVisible()
    await goTo(page, 'Agents')
    const before = await tabs(page).count()
    await bar(page).getByRole('button', { name: 'New chat with Ayan Prime' }).click()
    await expect(nav(page).getByRole('button', { name: 'Chats' })).toHaveAttribute('aria-current', 'page')
    await expect(tabs(page)).toHaveCount(before + 1)
    await goTo(page, 'Agents')
  })

  test('Set as main moves the crown', async () => {
    await bar(page)
      .getByRole('button', { name: /^Make Ayan Prime the main agent/ })
      .click()
    await expect(row(page, 'Ayan Prime')).toHaveAttribute('aria-description', 'Main agent')
    await expect(row(page, 'Polvo')).not.toHaveAttribute('aria-description', 'Main agent')
    await expect(bar(page).getByRole('button', { name: /^Make .* the main agent/ })).toHaveCount(0)
    await row(page, 'Polvo').click()
    await bar(page)
      .getByRole('button', { name: /^Make Polvo the main agent/ })
      .click()
    await expect(row(page, 'Polvo')).toHaveAttribute('aria-description', 'Main agent')
  })

  test('New agent creates it and lands on it', async () => {
    await list(page).getByRole('button', { name: 'New agent' }).click()
    await expect(page.getByText('You can customize this agent right after.')).toBeVisible()
    await page.getByRole('dialog').getByLabel('New agent').fill('Scout')
    await page.getByRole('button', { name: 'Create' }).click()
    await expect(row(page, 'Scout')).toHaveAttribute('aria-current', 'true')
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Scout')
    await expect(nav(page).getByRole('button', { name: 'Agents' })).toHaveAttribute('aria-current', 'page')
  })

  test('a change that fails says so, and the agent stays', async () => {
    await page.route('**/api/v1/**/agents/**', (route) =>
      route.request().method() === 'DELETE' ? route.fulfill({ status: 500, body: '{}' }) : route.fallback(),
    )
    const name = await page.locator('.detail-title strong').innerText()
    await page.getByRole('button', { name: 'Delete agent' }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Delete agent' }).click()
    await expect(page.locator('.app-failure')).toBeVisible()
    await expect(page.locator('.detail-title strong')).toHaveText(name)
    await page.getByRole('button', { name: 'Dismiss' }).click()
    await expect(page.locator('.app-failure')).toHaveCount(0)
    await page.unroute('**/api/v1/**/agents/**')
  })

  test('Delete agent removes it and selects the main agent', async () => {
    await detail(page).getByRole('button', { name: 'Delete agent' }).click()
    await page
      .getByRole('dialog', { name: 'Delete Scout?' })
      .getByRole('button', { name: 'Delete agent' })
      .click()
    await expect(row(page, 'Scout')).toHaveCount(0)
    await expect(row(page, 'Polvo')).toHaveAttribute('aria-current', 'true')
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Polvo')
  })

  test('on a phone the menu names its pages, and a round button makes an agent', async () => {
    await expect(nav(page).getByText('Skills')).toBeHidden()
    await page.setViewportSize({ width: 390, height: 844 })
    const back = page.getByRole('button', { name: /^Back/ })
    if (await back.isVisible()) await back.click()
    await page.getByRole('button', { name: 'Open menu' }).click()
    await expect(nav(page).getByText('Skills')).toBeVisible()
    await goTo(page, 'Agents')
    const add = list(page).getByRole('button', { name: 'New agent' })
    await expect(add).toHaveCount(1)
    const box = (await add.boundingBox())!
    expect(box.y).toBeGreaterThan(700)
    expect(box.width).toBe(56)
    await add.click()
    await expect(page.getByRole('dialog').getByLabel('New agent')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.getByRole('dialog')).toBeHidden()
    await page.setViewportSize({ width: 1300, height: 900 })
  })

  test('on a phone: list, then an agent, then back', async () => {
    await page.setViewportSize({ width: 390, height: 844 })
    await expect(list(page)).toBeVisible()
    await expect(detail(page)).toBeHidden()
    await expect(list(page).locator('.side-row[aria-current="true"]')).toHaveCount(0)
    await row(page, 'Nuva').click()
    await expect(list(page)).toBeHidden()
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Nuva')
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth),
    ).toBe(false)
    await shots(page, 'agents-phone')
    await expect(page.getByRole('button', { name: 'Back to agents' })).toBeFocused()
    await page.getByRole('button', { name: 'Back to agents' }).click()
    await expect(list(page)).toBeVisible()
    await expect(detail(page)).toBeHidden()
  })
})
