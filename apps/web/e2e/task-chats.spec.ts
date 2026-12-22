import { expect, test, type Page } from '@playwright/test'
import { mkdirSync, writeFileSync } from 'node:fs'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
const chats = (page: Page) => page.getByRole('region', { name: 'Chats', exact: true })
const openTask = async (page: Page) => {
  await page.getByRole('button', { name: 'Tasks', exact: true }).first().click()
  await page.getByRole('button', { name: 'List', exact: true }).click()
  await page.locator('.task-list').getByRole('button', { name: 'Fix the login', exact: true }).click()
}
/** Writes the task as an agent does. */
const write = (status: string) => {
  const folder = `${polvo.home}/Polvo/My space/tasks/fix-login`
  mkdirSync(folder, { recursive: true })
  writeFileSync(`${folder}/fix-login.md`, `---\nstatus: ${status}\n---\n# Fix the login\n\nIt fails on a phone.\n`)
}

test.beforeEach(async ({ page }) => {
  // Slow enough to write the file while the agent works.
  polvo = await startPolvo(4290, 300)
  await signIn(page, polvo)
  await skipOnboarding(page)
})
test.afterEach(async () => {
  await polvo?.stop()
})

test('an open task shows the chat that moved it, and opens it', async ({ page }) => {
  write('todo')
  await openTask(page)
  const task = page.getByRole('region', { name: 'Task', exact: true })
  await expect(task.getByText('It fails on a phone.')).toBeVisible()
  await expect(chats(page)).toHaveCount(0)

  // The owner's own move links nothing.
  await task.getByRole('button', { name: 'Status of this task: To do' }).click()
  await page.getByRole('button', { name: 'Doing', exact: true }).click()
  await expect(task.getByRole('button', { name: 'Status of this task: Doing' })).toBeVisible()

  await task.getByRole('button', { name: 'Start chat' }).click()
  const message = page.getByRole('textbox', { name: /message/i }).last()
  await expect(message).toHaveValue(/Work on the task/)
  await message.press('Enter')
  await expect(page.getByRole('button', { name: /^Stop/ }).first()).toBeVisible()
  write('done')
  await expect(page.getByText(/Scripted reply complete/).last()).toBeVisible()

  await openTask(page)
  const row = chats(page).getByRole('button')
  await expect(row).toHaveCount(1)
  await expect(row).toContainText('New conversation')
  await shots(page, 'task-chats')
  await row.click()
  await expect(page.getByText(/Scripted reply complete/).last()).toBeVisible()
})
