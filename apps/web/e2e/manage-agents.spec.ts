import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, startPolvo, type Polvo } from './polvo'

const nav = (page: Page) => page.getByRole('navigation', { name: 'Main' })
const goTo = (page: Page, name: string) => nav(page).getByRole('button', { name, exact: true }).click()
const row = (page: Page, name: string) =>
  page.locator('.agent-picks').getByRole('button').filter({ hasText: name })
const manage = async (page: Page) => {
  await goTo(page, 'Workspace')
  await page.getByRole('button', { name: 'Manage agents' }).click()
}

test.describe.serial('Managing agents', () => {
  let polvo: Polvo
  let page: Page
  let space: string

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4233, 40)
    page = await (await browser.newContext({ viewport: { width: 1300, height: 900 } })).newPage()
    await signIn(page, polvo)
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { root_path: join(polvo.dataDir, 'my-space'), name: 'My space' },
    })
    expect(created.ok()).toBe(true)
    space = (await created.json()).id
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
    await manage(page)
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  test('the button under the agents opens their settings, on the main agent', async () => {
    await expect(nav(page).getByRole('button', { name: 'Settings' })).toHaveAttribute('aria-current', 'page')
    await expect(page.getByRole('heading', { name: 'Agents', exact: true })).toBeVisible()
    await expect(row(page, 'Polvo')).toHaveAttribute('aria-description', 'Main agent')
    await expect(row(page, 'Polvo')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Polvo')
    await expect(page.getByRole('button', { name: 'Set as main' })).toHaveCount(0)
    await shots(page, 'manage-agents')
  })

  test('an agent that is working keeps its name, and what was typed stays', async () => {
    const message = 'Ayan is working. Rename it when it is done.'
    await page.route('**/agents/*', (route) =>
      route.fulfill({
        status: 409,
        json: { v: 1, error: { code: 'agent_busy', message, retry: 'never' } },
      }),
    )
    await row(page, 'Ayan').click()
    await page.getByLabel('Name', { exact: true }).fill('Ayan Prime')
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(page.locator('.app-failure')).toContainText(message)
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Ayan Prime')
    await expect(page.getByText('Unsaved changes')).toBeVisible()
    // The message is away from the buttons that try again.
    const toast = (await page.locator('.app-failure').boundingBox())!
    const bar = (await page.locator('.agent-save').boundingBox())!
    expect(toast.y + toast.height).toBeLessThan(bar.y)
    // On a phone it is under the header, which has the space switcher.
    const size = page.viewportSize()!
    await page.setViewportSize({ width: 390, height: 844 })
    const header = (await page.locator('.space-name:visible').boundingBox())!
    const narrow = (await page.locator('.app-failure').boundingBox())!
    expect(narrow.y).toBeGreaterThanOrEqual(header.y + header.height)
    await page.setViewportSize(size)
    await page.unroute('**/agents/*')
    await page.getByRole('button', { name: 'Dismiss' }).click()
    await page.getByRole('button', { name: 'Cancel' }).click()
  })

  test('a rename shows in the list, and an open chat that is not the main one stays open', async () => {
    const chat = await page.request.post(`${polvo.url}/api/v1/spaces/${space}/threads`, {
      headers: { Origin: polvo.url },
      data: { agent_id: 'ayan', title: 'Plans' },
    })
    expect(chat.ok()).toBe(true)
    await page.reload()
    await goTo(page, 'Workspace')
    await page.locator('.roster').getByText('Ayan', { exact: true }).click()
    await page.locator('.roster').getByRole('button', { name: /^Plans/ }).click()
    const tabs = page.locator('.pw-tab')
    await expect(tabs.filter({ hasText: 'Ayan · Plans' })).toBeVisible()
    await manage(page)
    // The list of the spaces is there before the details, and already has the new id.
    const details = `**/api/v1/spaces/${space}`
    await page.route(details, async (route) => {
      await new Promise((done) => setTimeout(done, 300))
      await route.continue()
    })
    await row(page, 'Ayan').click()
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Ayan')
    await page.getByLabel('Name', { exact: true }).fill('Ayan Prime')
    await expect(page.getByText('Unsaved changes')).toBeVisible()
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(row(page, 'Ayan Prime')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByText('Saved', { exact: true })).toBeVisible()
    const detail = await (await page.request.get(`${polvo.url}/api/v1/spaces/${space}`)).json()
    expect(detail.agents.map((agent: { id: string }) => agent.id)).toContain('ayan-prime')
    await goTo(page, 'Workspace')
    await expect(page.getByRole('region', { name: 'Chat with Ayan Prime' })).toBeVisible()
    await page.waitForTimeout(1000)
    await expect(tabs.filter({ hasText: 'Ayan Prime · Plans' })).toBeVisible()
    await page.unroute(details)
    await manage(page)
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Ayan Prime')
  })

  test('a name that is taken gets a number, and the page says so', async () => {
    await row(page, 'Pixel').click()
    await page.getByLabel('Name', { exact: true }).fill('Nuva')
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(page.getByText('Saved as Nuva 2. The name Nuva is not free here.')).toBeVisible()
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Nuva 2')
    await page.getByLabel('Name', { exact: true }).fill('Pixel')
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(page.getByText('Saved', { exact: true })).toBeVisible()
    await row(page, 'Ayan Prime').click()
  })

  test('what is typed while a save runs is kept, and is still to be saved', async () => {
    const editor = page.getByRole('textbox', { name: 'Personality' })
    let answer = () => {}
    let sent = 0
    const typed = new Promise<void>((done) => (answer = done))
    await page.route('**/agents/*', async (route) => {
      if (route.request().method() === 'PATCH') {
        sent += 1
        await typed
      }
      await route.continue()
    })
    await editor.click()
    await page.keyboard.press('ControlOrMeta+End')
    await page.keyboard.type(' First.')
    const saved = page.waitForResponse((response) => response.request().method() === 'PATCH')
    await page.keyboard.press('ControlOrMeta+s')
    await page.keyboard.type(' Second.')
    // One save at a time.
    await expect(page.getByRole('button', { name: 'Save changes' })).toBeDisabled()
    await page.keyboard.press('ControlOrMeta+s')
    answer()
    await saved
    expect(sent).toBe(1)
    await page.unroute('**/agents/*')
    await page.waitForTimeout(500)
    await expect(editor).toBeFocused()
    await page.keyboard.type(' Third.')
    await expect(editor).toHaveText('You are Ayan. First. Second. Third.')
    await expect(page.getByText('Unsaved changes')).toBeVisible()
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(page.getByText('Saved', { exact: true })).toBeVisible()
    await page.reload()
    await manage(page)
    await row(page, 'Ayan Prime').click()
    await expect(editor).toHaveText('You are Ayan. First. Second. Third.')
  })

  test('a change that is undone while it is being saved is still to be saved', async () => {
    const role = page.getByLabel('Role', { exact: true })
    let answer = () => {}
    const undone = new Promise<void>((done) => (answer = done))
    await page.route('**/agents/*', async (route) => {
      if (route.request().method() === 'PATCH') await undone
      await route.continue()
    })
    await role.fill('Pilot')
    const saved = page.waitForResponse((response) => response.request().method() === 'PATCH')
    await page.getByRole('button', { name: 'Save changes' }).click()
    await role.fill('Engineer')
    await expect(page.getByText('Unsaved changes')).toBeVisible()
    answer()
    await saved
    await page.unroute('**/agents/*')
    await page.waitForTimeout(500)
    await expect(role).toHaveValue('Engineer')
    await expect(page.getByText('Unsaved changes')).toBeVisible()
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(page.getByText('Saved', { exact: true })).toBeVisible()
    await page.reload()
    await manage(page)
    await row(page, 'Ayan Prime').click()
    await expect(role).toHaveValue('Engineer')
  })

  test('moving an agent off an account that is gone saves, and says so', async () => {
    const headers = { Origin: polvo.url }
    const added = await page.request.post(`${polvo.url}/api/v1/credentials/providers`, {
      headers,
      data: { provider: 'openrouter', alias: 'router', secret: 'made-up' },
    })
    expect(added.ok()).toBe(true)
    const detail = await (await page.request.get(`${polvo.url}/api/v1/spaces/${space}`)).json()
    const nuva = detail.agents.find((a: { name: string }) => a.name === 'Nuva').id
    const moved = await page.request.patch(`${polvo.url}/api/v1/spaces/${space}/agents/${nuva}`, {
      headers,
      data: { model: 'gone-model', account_alias: 'gone', use_default_model: false },
    })
    expect(moved.ok()).toBe(true)
    await page.reload()
    await manage(page)
    await row(page, 'Nuva').click()
    await page.getByRole('button', { name: 'Default model' }).click()
    await page.getByRole('option').filter({ hasText: /auto/i }).first().click()
    await page.getByRole('dialog').getByRole('button', { name: /Switch/ }).click()
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(page.getByRole('status').filter({ hasText: 'Saved' })).toBeVisible()
    await expect(page.getByText('Unsaved changes')).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Save changes' })).toBeDisabled()
    await row(page, 'Ayan Prime').click()
  })

  test('unsaved edits are still there after another agent and another page, and Cancel drops them', async () => {
    const role = page.getByLabel('Role', { exact: true })
    const before = await role.inputValue()
    await role.fill('Half written')
    await row(page, 'Nuva').click()
    await expect(role).toHaveValue('Strategist')
    await expect(page.getByText('Unsaved changes')).toHaveCount(0)
    await goTo(page, 'Wiki')
    await manage(page)
    await row(page, 'Ayan Prime').click()
    await expect(role).toHaveValue('Half written')
    await expect(page.getByText('Unsaved changes')).toBeVisible()
    await page.getByRole('button', { name: 'Cancel' }).click()
    await expect(role).toHaveValue(before)
    await row(page, 'Nuva').click()
    await row(page, 'Ayan Prime').click()
    await expect(role).toHaveValue(before)
  })

  test('Set as main moves the crown', async () => {
    for (const [name, other] of [
      ['Ayan Prime', 'Polvo'],
      ['Polvo', 'Ayan Prime'],
    ]) {
      await row(page, name).click()
      await page.getByRole('button', { name: 'Set as main' }).click()
      await expect(row(page, name)).toHaveAttribute('aria-description', 'Main agent')
      await expect(row(page, other)).not.toHaveAttribute('aria-description', 'Main agent')
      await expect(page.getByRole('button', { name: 'Set as main' })).toHaveCount(0)
    }
  })

  test('Add agent creates it and lands on it', async () => {
    await page.getByRole('button', { name: 'Add agent' }).click()
    await expect(page.getByText('You can customize this agent right after.')).toBeVisible()
    const dialog = page.getByRole('dialog')
    await dialog.getByLabel('New agent').fill('Owner')
    await page.getByRole('button', { name: 'Create' }).click()
    await expect(dialog.getByRole('alert')).toContainText('Choose another name')
    await dialog.getByLabel('New agent').fill('Scout')
    await expect(dialog.getByRole('alert')).toHaveCount(0)
    await page.getByRole('button', { name: 'Create' }).click()
    await expect(row(page, 'Scout')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Scout')
  })

  test('a change that fails says so, and the agent stays', async () => {
    await page.route('**/api/v1/**/agents/**', (route) =>
      route.request().method() === 'DELETE' ? route.fulfill({ status: 500, body: '{}' }) : route.fallback(),
    )
    await page.getByRole('button', { name: 'Delete agent' }).click()
    const ask = page.getByRole('dialog')
    await ask.getByRole('button', { name: 'Delete agent' }).click()
    await expect(ask.getByRole('alert')).toBeVisible()
    await ask.getByRole('button', { name: 'Cancel' }).click()
    await expect(row(page, 'Scout')).toBeVisible()
    await page.unroute('**/api/v1/**/agents/**')
  })

  test('a delete that is refused after the page moved on still says why', async () => {
    let refuse = () => {}
    const held = new Promise<void>((resolve) => (refuse = resolve))
    await page.route('**/api/v1/**/agents/**', async (route) => {
      if (route.request().method() !== 'DELETE') return route.fallback()
      await held
      await route.fulfill({
        status: 409,
        json: { v: 1, error: { code: 'agent_busy', message: 'This agent is working.', retry: 'never' } },
      })
    })
    await page.getByRole('button', { name: 'Delete agent' }).click()
    const ask = page.getByRole('dialog')
    await ask.getByRole('button', { name: 'Delete agent' }).click()
    await ask.getByRole('button', { name: 'Cancel' }).click()
    await row(page, 'Pixel').click()
    refuse()
    const why = page.getByRole('alert').filter({ hasText: 'Scout is working. Delete it when it is done.' })
    await expect(why).toBeVisible()
    await expect(page.getByRole('dialog')).toHaveCount(0)
    await why.getByRole('button', { name: 'Dismiss' }).click()
    await page.unroute('**/api/v1/**/agents/**')
    await row(page, 'Scout').click()
  })

  test('an agent whose settings did not load cannot be saved over', async () => {
    const detail = `**/api/v1/spaces/${space}`
    const agents = async () => (await (await page.request.get(`${polvo.url}/api/v1/spaces/${space}`)).json()).agents
    const before = await agents()
    await page.route(detail, (route) => route.fulfill({ status: 500, body: '{}' }))
    await page.reload()
    await manage(page)
    await row(page, 'Pixel').click()
    await expect(page.getByRole('alert').filter({ hasText: 'The settings of Pixel did not load.' })).toBeVisible()
    await expect(page.getByLabel('Name', { exact: true })).toBeHidden()
    await expect(page.getByRole('button', { name: 'Save changes' })).toBeHidden()
    expect(await agents()).toEqual(before)
    await page.unroute(detail)
    await page.reload()
    await manage(page)
    await row(page, 'Scout').click()
  })

  test('Delete agent removes it and selects the main agent', async () => {
    await page.getByRole('button', { name: 'Delete agent' }).click()
    await page
      .getByRole('dialog', { name: 'Delete Scout?' })
      .getByRole('button', { name: 'Delete agent' })
      .click()
    await expect(row(page, 'Scout')).toHaveCount(0)
    await expect(row(page, 'Polvo')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Polvo')
  })

  test('on a phone the menu leads there too', async () => {
    await page.setViewportSize({ width: 390, height: 844 })
    await page.getByRole('button', { name: 'Show agents' }).click()
    await page.getByRole('button', { name: 'Manage agents' }).click()
    await expect(page.locator('aside.roster')).toBeHidden()
    await expect(page.getByRole('heading', { name: 'Agents', exact: true })).toBeVisible()
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth),
    ).toBe(false)
    await shots(page, 'manage-agents-phone')
  })
})
