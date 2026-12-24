import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

const TRACE = /\/runs\/[^/]+\/trace$/
const nav = (page: Page) => page.getByRole('navigation', { name: 'Main' })
const rows = (page: Page) => page.getByRole('complementary', { name: 'Turns' }).locator('[data-turn]')
const turn = (page: Page) => page.getByRole('region', { name: 'Turn', exact: true })
const title = (page: Page) => turn(page).getByRole('heading', { level: 1 })

test.describe.serial('Logs', () => {
  let polvo: Polvo
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4371, 20)
    page = await (await browser.newContext({ viewport: { width: 1300, height: 900 } })).newPage()
    await signIn(page, polvo)
    await skipOnboarding(page)
    await expect(page.getByRole('region', { name: 'Chat with Polvo' })).toBeVisible({ timeout: 10_000 })
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  test('says that a new space has no turns, and what is kept', async () => {
    await nav(page).getByRole('button', { name: 'Logs' }).click()
    await expect(page).toHaveTitle(/^Logs · /)
    await expect(page.getByText('No turns yet', { exact: true })).toBeVisible()
    await expect(page.getByText(/^Polvo keeps every turn until you delete its chat/)).toBeVisible()
  })

  test('a turn in the chat leads to its trace, with the turn it gave to a teammate', async () => {
    await page.evaluate(async () => {
      const { spaces } = await (await fetch('/api/v1/spaces')).json()
      const headers = { 'Content-Type': 'application/json' }
      await fetch(`/api/v1/spaces/${spaces[0].id}/agents`, { method: 'POST', headers, body: '{"name":"Ada"}' })
    })
    await page.reload()
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await chat.getByRole('textbox', { name: 'Message Polvo' }).fill('delegate to ada: ![x](https://images.example/x.png)')
    await chat.getByRole('button', { name: 'Send message' }).click()
    await chat.getByRole('button', { name: 'Log of this turn' }).first().click()

    await expect(title(page)).toHaveText(/^Done in /)
    await expect(title(page)).toBeFocused()
    const happened = turn(page).getByRole('list', { name: 'What happened' })
    await expect(happened.getByRole('listitem').first()).toContainText('You')
    await expect(happened).toContainText('scripted-v1')
    const call = happened.getByRole('button', { name: /^Delegate task/ })
    await call.click()
    await expect(call).toHaveAttribute('aria-expanded', 'true')
    // Plain text: the Markdown of a tool's input draws nothing.
    await expect(happened).toContainText('task: ![x](https://images.example/x.png)')
    await expect(happened.locator('img')).toHaveCount(0)
    await shots(page, 'logs-trace')

    const given = happened.locator('[data-turn]')
    await expect(given).toContainText('Done')
    await given.press('Enter')
    await expect(happened.getByRole('listitem').first()).toContainText('task')
    await expect(title(page)).toBeFocused()
    // Back at the turn before, as it was left, on the row that led away.
    await page.keyboard.press('Escape')
    await expect(call).toHaveAttribute('aria-expanded', 'true')
    await expect(given).toBeFocused()
    await turn(page).getByRole('button', { name: 'Open chat' }).click()
    await expect(chat).toBeVisible()
  })

  test('lists the turns, and Escape gives the focus back to the row', async () => {
    await nav(page).getByRole('button', { name: 'Logs' }).click()
    await expect(rows(page).first()).toContainText(/Done.*tokens/)
    await rows(page).first().press('Enter')
    await expect(title(page)).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(turn(page)).toHaveCount(0)
    await expect(rows(page).first()).toBeFocused()
  })

  test('says when a turn did not load, and tries again', async () => {
    await page.route(TRACE, (route) => route.fulfill({ status: 500, body: '' }))
    await rows(page).first().click()
    await expect(turn(page).getByText('This turn did not load')).toBeVisible()
    await page.unroute(TRACE)
    await turn(page).getByRole('button', { name: 'Try again' }).click()
    await expect(title(page)).toHaveText(/^Done in /)
  })

  test('on a phone the turn fills the screen, and Back leads to its row', async () => {
    await page.setViewportSize({ width: 390, height: 844 })
    const back = turn(page).getByRole('button', { name: 'Back to turns' })
    await expect(rows(page).first()).toBeHidden()
    expect(await page.locator('.trace').evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0)
    await back.click()
    await expect(rows(page).first()).toBeFocused()
  })
})
