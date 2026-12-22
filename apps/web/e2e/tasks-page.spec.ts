import { expect, test, type Page } from '@playwright/test'
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
let folder: string
const file = (name: string) => `${folder}/${name}`
const read = (name: string) => readFileSync(file(name), 'utf8')
const task = (title: string, order: number | null, status = 'todo', body = '') =>
  `---\nstatus: ${status}\n${order === null ? '' : `order: ${order}\n`}---\n# ${title}\n${body && `\n${body}\n`}`
/** Writes a file as an agent does. */
const write = (name: string, text: string) => {
  mkdirSync(folder, { recursive: true })
  writeFileSync(file(name), text)
}
const group = (page: Page, name: string) => page.locator('.task-list').getByRole('region', { name, exact: true })
const titles = (page: Page, name: string) => group(page, name).locator('.task-name')
const row = (page: Page, title: string) => page.locator('.task-list').getByRole('button', { name: title, exact: true })
const open = (page: Page) => page.getByRole('region', { name: 'Task', exact: true })
const description = (page: Page) => open(page).getByRole('textbox', { name: 'Description' })
const comment = (page: Page) => open(page).getByRole('textbox', { name: 'Add a comment' })
const openTasks = (page: Page) => page.getByRole('button', { name: 'Tasks', exact: true }).first().click()
const act = async (page: Page, title: string, action: string) => {
  await row(page, title).hover()
  await page.getByRole('button', { name: `Actions for ${title}` }).click()
  await page.getByRole('button', { name: action, exact: true }).click()
}

test.beforeEach(async ({ page }) => {
  polvo = await startPolvo(4286, 20)
  folder = `${polvo.home}/Polvo/My space/tasks`
  await signIn(page, polvo)
  await skipOnboarding(page)
  await openTasks(page)
})
test.afterEach(async () => {
  await polvo?.stop()
})

test('several tasks are typed in a row, and each one becomes a file', async ({ page }) => {
  await expect(page.getByText('Nothing to do yet')).toBeVisible()
  await shots(page, 'tasks-empty')
  await page.getByRole('button', { name: 'Add your first task' }).click()
  for (const title of ['Fix the login', 'Fix the login', 'Write the news']) {
    await page.keyboard.type(title)
    await page.keyboard.press('Enter')
  }
  await expect(titles(page, 'To do')).toHaveText(['Fix the login', 'Fix the login', 'Write the news'])
  await expect(page.getByRole('textbox', { name: 'Add a task' })).toBeFocused()
  await expect.poll(() => existsSync(folder) && readdirSync(folder).filter((name) => name.endsWith('.md')).sort()).toEqual([
    'fix-the-login-2.md',
    'fix-the-login.md',
    'write-the-news.md',
  ])
  expect(read('write-the-news.md')).toBe('---\nstatus: todo\norder: 3000\n---\n# Write the news\n')

  await page.getByRole('textbox', { name: 'Add a task' }).blur()
  await page.keyboard.press('n')
  await expect(page.getByRole('textbox', { name: 'Add a task' })).toBeFocused()
  await expect(page.getByRole('textbox', { name: 'Add a task' })).toHaveValue('')
})

test('a task moves by its menu and by the keyboard, and only its number changes', async ({ page }) => {
  write('a.md', task('Alpha', 1000, 'todo', 'status: done'))
  write('b.md', task('Beta', 2000).replaceAll('\n', '\r\n'))
  write('c.md', task('Gamma', 3000))
  await expect(titles(page, 'To do')).toHaveText(['Alpha', 'Beta', 'Gamma'])

  await act(page, 'Gamma', 'Move to top')
  await expect(titles(page, 'To do')).toHaveText(['Gamma', 'Alpha', 'Beta'])
  await expect.poll(() => read('c.md')).toBe(task('Gamma', 0))

  await row(page, 'Beta').focus()
  await page.keyboard.press('Alt+ArrowUp')
  await expect(titles(page, 'To do')).toHaveText(['Gamma', 'Beta', 'Alpha'])
  await expect(row(page, 'Beta')).toBeFocused()
  await expect(page.locator('.task-moved')).toHaveText('Beta: 2 of 3')
  await page.keyboard.press('Alt+ArrowUp')
  await page.keyboard.press('Alt+ArrowUp')
  await expect(titles(page, 'To do')).toHaveText(['Beta', 'Gamma', 'Alpha'])
  await expect.poll(() => read('b.md')).toBe(task('Beta', -1000).replaceAll('\n', '\r\n'))
  expect(read('a.md')).toBe(task('Alpha', 1000, 'todo', 'status: done'))

  await act(page, 'Alpha', 'Doing')
  await expect(titles(page, 'Doing')).toHaveText(['Alpha'])
  await expect(row(page, 'Alpha')).toBeFocused()
  await page.getByRole('button', { name: 'Status of Gamma: To do' }).click()
  await page.getByRole('button', { name: 'Done', exact: true }).click()
  await expect(titles(page, 'Done')).toHaveText(['Gamma'])
  await expect.poll(() => read('c.md')).toBe(task('Gamma', null, 'done'))
  await page.reload()
  await openTasks(page)
  await expect(titles(page, 'Doing')).toHaveText(['Alpha'])
  await expect(titles(page, 'To do')).toHaveText(['Beta'])
})

test('tasks without a number get one when a task moves between them', async ({ page }) => {
  for (const name of ['a', 'b', 'c', 'd']) write(`${name}.md`, `# Task ${name}\n`)
  await expect(titles(page, 'To do')).toHaveText(['Task a', 'Task b', 'Task c', 'Task d'])
  await act(page, 'Task d', 'Move up')
  await expect(titles(page, 'To do')).toHaveText(['Task a', 'Task b', 'Task d', 'Task c'])
  await expect.poll(() => read('d.md')).toBe('---\norder: 3000\n---\n# Task d\n')
  expect(read('a.md')).toBe('---\norder: 1000\n---\n# Task a\n')
  expect(read('c.md')).toBe('# Task c\n')
})

test('a description saves itself, and keeps what an agent changes around it', async ({ page }) => {
  write('a.md', task('Alpha', 1000, 'todo', 'Old text'))
  write('b.md', task('Beta', 2000))
  await row(page, 'Alpha').click()
  await expect(description(page)).toContainText('Old text')
  await description(page).click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('Mine')
  // Before the save: the draft moves onto the new status.
  write('a.md', task('Alpha', 1000, 'doing', 'Old text'))
  await expect.poll(() => read('a.md')).toBe(task('Alpha', 1000, 'doing', 'Mine'))
  await expect(open(page).getByRole('button', { name: /^Status of/ })).toHaveText('Doing')

  // Closed or changed for another task before the save.
  await description(page).click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('Closed at once')
  await row(page, 'Beta').click()
  await expect.poll(() => read('a.md')).toContain('Closed at once')
  await expect(description(page)).toHaveText('')
  await description(page).click()
  await page.keyboard.type('First words')
  await page.getByRole('button', { name: 'Close task' }).click()
  await expect(open(page)).toBeHidden()
  await expect(row(page, 'Beta')).toBeFocused()
  await expect.poll(() => read('b.md')).toBe(task('Beta', 2000, 'todo', 'First words'))
})

test('two texts for one description are shown, and none is lost', async ({ page }) => {
  write('a.md', task('Alpha', 1000, 'todo', 'Old text'))
  await row(page, 'Alpha').click()
  await expect(description(page)).toContainText('Old text')
  await description(page).click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('Mine')
  write('a.md', task('Alpha', 1000, 'doing', 'Theirs'))
  await expect(open(page).getByRole('button', { name: /mine/i })).toBeVisible()
  await expect(description(page)).toHaveText('Mine')
  await shots(page, 'tasks-conflict')
  await page.waitForTimeout(1300)
  expect(read('a.md')).toContain('Theirs')
  // It waits, also when the task was closed.
  await page.getByRole('button', { name: 'Close task' }).click()
  await row(page, 'Alpha').click()
  await expect(description(page)).toHaveText('Mine')
  await open(page).getByRole('button', { name: /mine/i }).click()
  await expect.poll(() => read('a.md')).toBe(task('Alpha', 1000, 'doing', 'Mine'))
})

test('a title is changed in the page', async ({ page }) => {
  write('a.md', task('Alpha', 1000, 'todo', 'Text'))
  await row(page, 'Alpha').click()
  const title = open(page).getByRole('textbox', { name: 'Title' })
  await title.fill('Not this')
  await title.press('Escape')
  await expect(title).toHaveValue('Alpha')
  await title.fill('Better  name')
  await title.press('Enter')
  await expect(row(page, 'Better name')).toBeVisible()
  await expect.poll(() => read('a.md')).toBe(task('Better name', 1000, 'todo', 'Text'))
})

test('comments of the owner and of agents, and one that is still being written', async ({ page }) => {
  write('a.md', task('Alpha', 1000))
  write('b.md', task('Beta', 2000))
  await row(page, 'Alpha').click()
  await comment(page).fill('A **first** word')
  await comment(page).press('ControlOrMeta+Enter')
  const comments = open(page).getByRole('region', { name: 'Comments' })
  await expect(comments.getByRole('article')).toHaveText([/^You.*A first word$/])
  await expect(comment(page)).toHaveValue('')
  await expect.poll(() => JSON.parse(read('a.comments.jsonl'))).toMatchObject({ by: 'owner', text: 'A **first** word' })

  await comment(page).fill('Half a th')
  write('a.comments.jsonl', read('a.comments.jsonl') + '{"by":"polvo","at":"2026-01-02T03:04:05Z","text":"Done"}\nnot a comment\n')
  await expect(comments.getByRole('article')).toHaveCount(2)
  await expect(comments).toContainText('not a comment')
  write('a.md', task('Alpha', 1000, 'doing'))
  await expect(titles(page, 'Doing')).toHaveText(['Alpha'])
  await expect(comment(page)).toHaveValue('Half a th')
  await row(page, 'Beta').click()
  await expect(comment(page)).toHaveValue('')
  await page.reload()
  await openTasks(page)
  await row(page, 'Alpha').click()
  await expect(comment(page)).toHaveValue('Half a th')
})

test('a file with an unknown status is marked, and a task is deleted with its comments', async ({ page }) => {
  write('a.md', task('Alpha', 1000, 'blocked'))
  write('b.md', task('Beta', 2000))
  write('b.comments.jsonl', '{"by":"polvo","text":"Hi"}\n')
  await row(page, 'Beta').click()
  await open(page).getByRole('button', { name: 'Actions for this task' }).click()
  await page.getByRole('button', { name: 'Delete task' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete task' }).click()
  await expect(open(page)).toBeHidden()
  await expect(titles(page, 'To do')).toHaveText(['Alpha'])
  expect(readdirSync(folder)).toEqual(['a.md'])

  await row(page, 'Alpha').click()
  await expect(description(page)).toBeVisible()
  rmSync(file('a.md'))
  await expect(open(page).getByText('This task was deleted')).toBeVisible()
  await open(page).getByRole('button', { name: 'Close', exact: true }).click()
  write('a.md', task('Alpha', 1000, 'blocked'))
  await page.getByRole('button', { name: 'Check this file' }).click()
  await expect(page.getByRole('button', { name: 'Workspace', exact: true }).first()).toHaveAttribute('aria-current', 'page')
  await expect(page.getByText('blocked')).toBeVisible()
})

test('old done tasks wait behind a button', async ({ page }) => {
  for (let i = 0; i < 12; i++) write(`d${i}.md`, task(`Old ${i}`, null, 'done'))
  await expect(titles(page, 'Done')).toHaveCount(10)
  await page.getByRole('button', { name: 'Show all (12)' }).click()
  await expect(titles(page, 'Done')).toHaveCount(12)
})

test.describe('on a phone', () => {
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 }, contextOptions: { reducedMotion: 'no-preference' } })

  test('a task covers the list, and a swipe or the arrow goes back', async ({ page }) => {
    write('a.md', task('Alpha', 1000, 'todo', 'Text'))
    const cdp = await page.context().newCDPSession(page)
    const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', x?: number) =>
      cdp.send('Input.dispatchTouchEvent', { type, touchPoints: x === undefined ? [] : [{ x, y: 500 }] })
    const swipe = async (to: number) => {
      await touch('touchStart', 60)
      for (let x = 60; x <= to; x += 15) await touch('touchMove', x)
      await page.waitForTimeout(150)
      await touch('touchEnd')
    }
    await row(page, 'Alpha').tap()
    await expect(description(page)).toContainText('Text')
    await shots(page, 'tasks-open')
    await expect.poll(async () => (await open(page).boundingBox())!.x).toBe(0)
    // Not far enough.
    await swipe(120)
    await expect.poll(async () => (await open(page).boundingBox())!.x).toBe(0)
    await swipe(330)
    await expect(open(page)).toBeHidden()
    await expect(page.locator('.nav')).toHaveAttribute('inert', '')
    await expect(page.getByRole('region', { name: 'Tasks', exact: true })).not.toHaveAttribute('inert')

    await row(page, 'Alpha').tap()
    await page.getByRole('button', { name: 'Back to tasks' }).tap()
    await expect(open(page)).toBeHidden()
    // On the list a swipe still opens the menu.
    await swipe(330)
    await expect(page.locator('.nav')).not.toHaveAttribute('inert')
  })
})
