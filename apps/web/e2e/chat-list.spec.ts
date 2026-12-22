import { expect, test, type Page } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

test.describe.serial('The chats of an agent in the sidebar', () => {
  let polvo: Polvo
  let page: Page
  const rows = () => page.getByRole('list', { name: 'Polvo chats' }).getByRole('listitem')
  const titles = () => rows().locator('> button > span').allTextContents()

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4240, 40, '--dev-space', 's1')
    page = await (await browser.newContext({ viewport: { width: 1300, height: 900 } })).newPage()
    await signIn(page, polvo)
    await expect(page.getByRole('region', { name: 'Chat with Polvo' })).toBeVisible({ timeout: 10_000 })
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  test('the main chat comes first, before newer chats', async () => {
    await expect(rows()).toHaveCount(1)
    for (const count of [2, 3]) {
      await page.getByRole('button', { name: 'Actions for Polvo' }).click()
      await page.getByRole('button', { name: 'Create new chat' }).click()
      await expect(rows()).toHaveCount(count)
    }
    expect(await titles()).toEqual(['Main chat', 'New conversation', 'New conversation'])
    // The main chat has no menu: it cannot be deleted.
    await expect(rows().first().getByRole('button', { name: /^Actions for/ })).toHaveCount(0)
  })

  test('a chat is deleted after asking, and its pane moves to the main chat', async () => {
    const open = rows().filter({ has: page.locator('[aria-current="page"]') })
    await expect(open).toHaveCount(1)
    await open.hover()
    // The "…" stays inside its row, even beside a title that is cut.
    const more = open.getByRole('button', { name: 'Actions for New conversation' })
    const [row, menu] = await Promise.all([open.boundingBox(), more.boundingBox()])
    expect(menu!.x + menu!.width).toBeLessThanOrEqual(row!.x + row!.width + 0.5)
    await open.getByRole('button', { name: 'Actions for New conversation' }).click()
    await page.getByRole('button', { name: 'Delete conversation' }).click()
    const ask = page.getByRole('dialog', { name: 'Delete this conversation?' })
    await expect(ask).toBeVisible()
    await ask.getByRole('button', { name: 'Cancel' }).click()
    await expect(rows()).toHaveCount(3)

    await open.hover()
    await open.getByRole('button', { name: 'Actions for New conversation' }).click()
    await page.getByRole('button', { name: 'Delete conversation' }).click()
    await ask.getByRole('button', { name: 'Delete conversation' }).click()
    await expect(ask).toBeHidden()
    await expect(rows()).toHaveCount(2)
    expect(await titles()).toEqual(['Main chat', 'New conversation'])
    // The pane that showed it now shows the main chat.
    await expect(rows().first().locator('[aria-current="page"]')).toHaveCount(1)
    await expect(page.getByText('Chat unavailable')).toHaveCount(0)
  })
})
