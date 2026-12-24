import { expect, test, type Page } from '@playwright/test'
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname } from 'node:path'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
let folder: string
const file = (name: string) => `${folder}/${name}`
const read = (name: string) => readFileSync(file(name), 'utf8')
const task = (title: string, order: number | null, status = 'todo', body = '') =>
  `---\nstatus: ${status}\n${order === null ? '' : `order: ${order}\n`}---\n# ${title}\n${body && `\n${body}\n`}`
/** Writes a file as an agent does. */
const write = (name: string, text: string) => {
  mkdirSync(dirname(file(name)), { recursive: true })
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
  await page.getByRole('button', { name: 'List', exact: true }).click()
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
  await expect.poll(() => existsSync(folder) && readdirSync(folder).sort()).toEqual([
    'fix-the-login',
    'fix-the-login-2',
    'write-the-news',
  ])
  await expect.poll(() => read('write-the-news/write-the-news.md')).toBe('---\nstatus: todo\norder: 3000\n---\n# Write the news\n')

  await page.getByRole('textbox', { name: 'Add a task' }).blur()
  await page.keyboard.press('n')
  await expect(page.getByRole('textbox', { name: 'Add a task' })).toBeFocused()
  await expect(page.getByRole('textbox', { name: 'Add a task' })).toHaveValue('')
})

test('a task moves by its menu and by the keyboard, and only its number changes', async ({ page }) => {
  write('a/a.md', task('Alpha', 1000, 'todo', 'status: done'))
  write('b/b.md', task('Beta', 2000).replaceAll('\n', '\r\n'))
  write('c/c.md', task('Gamma', 3000))
  await expect(titles(page, 'To do')).toHaveText(['Alpha', 'Beta', 'Gamma'])

  await act(page, 'Gamma', 'Move to top')
  await expect(titles(page, 'To do')).toHaveText(['Gamma', 'Alpha', 'Beta'])
  await expect.poll(() => read('c/c.md')).toBe(task('Gamma', 0))

  await row(page, 'Beta').focus()
  await page.keyboard.press('Alt+ArrowUp')
  await expect(titles(page, 'To do')).toHaveText(['Gamma', 'Beta', 'Alpha'])
  await expect(row(page, 'Beta')).toBeFocused()
  await expect(page.locator('.task-moved')).toHaveText('Beta, To do, 2 of 3')
  await page.keyboard.press('Alt+ArrowUp')
  await page.keyboard.press('Alt+ArrowUp')
  await expect(titles(page, 'To do')).toHaveText(['Beta', 'Gamma', 'Alpha'])
  await expect.poll(() => read('b/b.md')).toBe(task('Beta', -1000).replaceAll('\n', '\r\n'))
  expect(read('a/a.md')).toBe(task('Alpha', 1000, 'todo', 'status: done'))

  await act(page, 'Alpha', 'Doing')
  await expect(titles(page, 'Doing')).toHaveText(['Alpha'])
  await expect(row(page, 'Alpha')).toBeFocused()
  await page.getByRole('button', { name: 'Status of Gamma: To do' }).click()
  await page.getByRole('button', { name: 'Done', exact: true }).click()
  await expect(titles(page, 'Done')).toHaveText(['Gamma'])
  await expect.poll(() => read('c/c.md')).toBe(task('Gamma', null, 'done'))
  await page.reload()
  await openTasks(page)
  await expect(titles(page, 'Doing')).toHaveText(['Alpha'])
  await expect(titles(page, 'To do')).toHaveText(['Beta'])
})

test('tasks without a number get one when a task moves between them', async ({ page }) => {
  for (const name of ['a', 'b', 'c', 'd']) write(`${name}/${name}.md`, `# Task ${name}\n`)
  await expect(titles(page, 'To do')).toHaveText(['Task a', 'Task b', 'Task c', 'Task d'])
  await act(page, 'Task d', 'Move up')
  await expect(titles(page, 'To do')).toHaveText(['Task a', 'Task b', 'Task d', 'Task c'])
  await expect.poll(() => read('d/d.md')).toBe('---\norder: 3000\n---\n# Task d\n')
  expect(read('a/a.md')).toBe('---\norder: 1000\n---\n# Task a\n')
  expect(read('c/c.md')).toBe('# Task c\n')
})

test('a description saves itself, and keeps what an agent changes around it', async ({ page }) => {
  write('a/a.md', task('Alpha', 1000, 'todo', 'Old text'))
  write('b/b.md', task('Beta', 2000))
  await row(page, 'Alpha').click()
  await expect(description(page)).toContainText('Old text')
  await description(page).click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('Mine')
  // Before the save: the draft moves onto the new status.
  write('a/a.md', task('Alpha', 1000, 'doing', 'Old text'))
  await expect.poll(() => read('a/a.md')).toBe(task('Alpha', 1000, 'doing', 'Mine'))
  await expect(open(page).getByRole('button', { name: /^Status of/ })).toHaveText('Doing')

  // Closed or changed for another task before the save.
  await description(page).click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('Closed at once')
  await row(page, 'Beta').click()
  await expect.poll(() => read('a/a.md')).toContain('Closed at once')
  await expect(description(page)).toHaveText('')
  await description(page).click()
  await page.keyboard.type('First words')
  await page.getByRole('button', { name: 'Close task' }).click()
  await expect(open(page)).toBeHidden()
  await expect(row(page, 'Beta')).toBeFocused()
  await expect.poll(() => read('b/b.md')).toBe(task('Beta', 2000, 'todo', 'First words'))
})

test('two texts for one description are shown, and none is lost', async ({ page }) => {
  write('a/a.md', task('Alpha', 1000, 'todo', 'Old text'))
  await row(page, 'Alpha').click()
  await expect(description(page)).toContainText('Old text')
  await description(page).click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('Mine')
  write('a/a.md', task('Alpha', 1000, 'doing', 'Theirs'))
  await expect(open(page).getByRole('button', { name: /mine/i })).toBeVisible()
  await expect(description(page)).toHaveText('Mine')
  await shots(page, 'tasks-conflict')
  await page.waitForTimeout(1300)
  expect(read('a/a.md')).toContain('Theirs')
  // It waits, also when the task was closed.
  await page.getByRole('button', { name: 'Close task' }).click()
  await row(page, 'Alpha').click()
  await expect(description(page)).toHaveText('Mine')
  await open(page).getByRole('button', { name: /mine/i }).click()
  await expect.poll(() => read('a/a.md')).toBe(task('Alpha', 1000, 'doing', 'Mine'))
})

test('a title is changed in the page', async ({ page }) => {
  write('a/a.md', task('Alpha', 1000, 'todo', 'Text'))
  await row(page, 'Alpha').click()
  const title = open(page).getByRole('textbox', { name: 'Title' })
  await title.fill('Not this')
  await title.press('Escape')
  await expect(title).toHaveValue('Alpha')
  await title.fill('Better  name')
  await title.press('Enter')
  await expect(row(page, 'Better name')).toBeVisible()
  await expect.poll(() => read('a/a.md')).toBe(task('Better name', 1000, 'todo', 'Text'))
})

test('comments of the owner and of agents, and one that is still being written', async ({ page }) => {
  write('a/a.md', task('Alpha', 1000))
  write('b/b.md', task('Beta', 2000))
  await row(page, 'Alpha').click()
  await comment(page).fill('A **first** word')
  await comment(page).press('ControlOrMeta+Enter')
  const comments = open(page).getByRole('region', { name: 'Comments' })
  await expect(comments.getByRole('article')).toHaveText([/^You.*A first word$/])
  await expect(comment(page)).toHaveValue('')
  await expect.poll(() => JSON.parse(read('a/comments.jsonl'))).toMatchObject({ by: 'owner', text: 'A **first** word' })

  await comment(page).fill('Half a th')
  write('a/comments.jsonl', read('a/comments.jsonl') + '{"by":"polvo","at":"2026-01-02T03:04:05Z","text":"Done"}\nnot a comment\n')
  await expect(comments.getByRole('article')).toHaveCount(2)
  await expect(comments).toContainText('not a comment')
  write('a/a.md', task('Alpha', 1000, 'doing'))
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
  write('a/a.md', task('Alpha', 1000, 'blocked'))
  write('b/b.md', task('Beta', 2000))
  write('b/comments.jsonl', '{"by":"polvo","text":"Hi"}\n')
  await row(page, 'Beta').click()
  await open(page).getByRole('button', { name: 'Actions for this task' }).click()
  await page.getByRole('button', { name: 'Delete task' }).click()
  await expect(page.getByRole('dialog')).toContainText('“Beta” and its comments are deleted.')
  await page.getByRole('dialog').getByRole('button', { name: 'Delete task' }).click()
  await expect(open(page)).toBeHidden()
  await expect(titles(page, 'To do')).toHaveText(['Alpha'])
  await expect(row(page, 'Alpha')).toBeFocused()
  expect(readdirSync(folder)).toEqual(['a'])

  await row(page, 'Alpha').click()
  await expect(description(page)).toBeVisible()
  rmSync(file('a/a.md'))
  await expect(open(page).getByText('This task was deleted')).toBeVisible()
  await open(page).getByRole('button', { name: 'Close', exact: true }).click()
  write('a/a.md', task('Alpha', 1000, 'blocked'))
  await page.getByRole('button', { name: 'Check this file' }).click()
  await expect(page.getByRole('button', { name: 'Workspace', exact: true }).first()).toHaveAttribute('aria-current', 'page')
  await expect(page.getByText('blocked')).toBeVisible()
})

test('a new task leaves a folder that is there alone', async ({ page }) => {
  write('plan/comments.jsonl', '{"by":"polvo","text":"Old"}\n')
  mkdirSync(file('news'))
  await page.getByRole('button', { name: 'Add your first task' }).click()
  for (const title of ['Plan', 'News', 'Target']) {
    await page.keyboard.type(title)
    await page.keyboard.press('Enter')
  }
  for (const id of ['plan-2', 'news-2', 'target-2']) await expect.poll(() => existsSync(file(`${id}/${id}.md`))).toBe(true)
  expect(readdirSync(file('plan'))).toEqual(['comments.jsonl'])
  await expect(titles(page, 'To do')).toHaveText(['Plan', 'News', 'Target'])
})

test('files of an agent are linked from the folder of the task, and deleted with it', async ({ page }) => {
  write('a/a.md', task('Alpha', 1000, 'todo', '[The notes](files/notes.md) and [the other task](../b/b.md)'))
  write('b/b.md', task('Beta', 2000))
  write('a/files/notes.md', '# Notes of the agent\n')
  write('a/research.md', '# Research\n')
  await expect(titles(page, 'To do')).toHaveText(['Alpha', 'Beta'])
  for (const [link, text] of [['The notes', 'Notes of the agent'], ['the other task', 'Beta']]) {
    await row(page, 'Alpha').click()
    await description(page).getByText(link).click()
    await expect(page.getByRole('button', { name: 'Workspace', exact: true }).first()).toHaveAttribute('aria-current', 'page')
    await expect(page.getByRole('heading', { name: text })).toBeVisible()
    await openTasks(page)
  }
  await row(page, 'Alpha').click()
  await open(page).getByRole('button', { name: 'Actions for this task' }).click()
  await page.getByRole('button', { name: 'Delete task' }).click()
  await expect(page.getByRole('dialog')).toContainText('its comments and 2 other files in its folder are deleted')
  await shots(page, 'tasks-delete')
  await page.getByRole('dialog').getByRole('button', { name: 'Delete task' }).click()
  await expect(open(page)).toBeHidden()
  expect(readdirSync(folder)).toEqual(['b'])
})

test('a comment that is sent slowly leaves newer text alone', async ({ page }) => {
  write('a/a.md', task('Alpha', 1000))
  write('b/b.md', task('Beta', 2000))
  let answer = () => {}
  const held = new Promise<void>((resolve) => (answer = resolve))
  await page.route('**/comments', async (route) => {
    await held
    await route.continue()
  })
  await row(page, 'Alpha').click()
  await comment(page).fill('One\nTwo')
  await comment(page).press('ControlOrMeta+Enter')
  await row(page, 'Beta').click()
  await row(page, 'Alpha').click()
  await comment(page).fill('Newer')
  answer()
  const said = open(page).getByRole('region', { name: 'Comments' }).getByRole('article')
  await expect(said).toHaveCount(1)
  await expect(said.locator('p')).toHaveText('One\nTwo', { useInnerText: true })
  await expect(comment(page)).toHaveValue('Newer')
  // Another page is open when the answer comes.
  await comment(page).press('ControlOrMeta+Enter')
  await page.getByRole('button', { name: 'Workspace', exact: true }).first().click()
  await expect.poll(() => read('a/comments.jsonl')).toContain('Newer')
  await openTasks(page)
  await expect(said).toHaveCount(2)
  await expect(comment(page)).toHaveValue('')
})

test('new tasks that wait for a slow server are not lost with the page, and none comes twice', async ({ page }) => {
  write('a/a.md', task('Alpha', 1000))
  await expect(titles(page, 'To do')).toHaveText(['Alpha'])
  // The first one is saved, but its answer never comes back.
  await page.route('**/file', async (route) => {
    if (route.request().method() !== 'POST') return route.continue()
    await route.fetch()
    await new Promise(() => {})
  })
  const add = page.getByRole('textbox', { name: 'Add a task' })
  for (const title of ['Buy milk', 'Call the bank', 'Write the news']) {
    await add.fill(title)
    await add.press('Enter')
  }
  await expect(page.getByText('Saving…')).toBeVisible()
  await expect.poll(() => existsSync(file('buy-milk/buy-milk.md'))).toBe(true)
  await expect(page.getByRole('alert')).toBeHidden()
  // Another page of the app is no reason to send them again.
  await page.getByRole('button', { name: 'Workspace', exact: true }).first().click()
  await openTasks(page)
  await expect(titles(page, 'To do')).toHaveText(['Alpha', 'Buy milk', 'Call the bank', 'Write the news'])
  await expect(page.getByRole('alert')).toBeHidden()

  // The browser asks first, and the owner leaves anyway.
  page.once('dialog', (dialog) => dialog.accept())
  await page.reload()
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await openTasks(page)
  // The reload ends the first request, so the next one can still get through.
  const lost = page.getByRole('alert').getByRole('listitem')
  await expect(lost.last()).toHaveText('Write the news')
  await expect(lost.filter({ hasText: 'Buy milk' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Try again' }).click()
  await expect.poll(() => existsSync(file('write-the-news/write-the-news.md'))).toBe(true)
  await expect(titles(page, 'To do')).toHaveCount(4)
  await expect(page.getByRole('alert')).toBeHidden()
  expect(readdirSync(folder).sort()).toEqual(['a', 'buy-milk', 'call-the-bank', 'write-the-news'])
})

test('comments typed in two tabs are both kept', async ({ page, context }) => {
  write('a/a.md', task('Alpha', 1000))
  write('b/b.md', task('Beta', 2000))
  const other = await context.newPage()
  await other.goto(polvo.url)
  await openTasks(other)
  await row(page, 'Alpha').click()
  await comment(page).fill('On Alpha')
  await row(other, 'Beta').click()
  await comment(other).fill('On Beta')
  await page.reload()
  await openTasks(page)
  await row(page, 'Alpha').click()
  await expect(comment(page)).toHaveValue('On Alpha')
  await row(page, 'Beta').click()
  await expect(comment(page)).toHaveValue('On Beta')
})

test('a new task that is still being saved shows when the owner comes back', async ({ page }) => {
  write('a/a.md', task('Alpha', 1000))
  await expect(titles(page, 'To do')).toHaveText(['Alpha'])
  let answer = () => {}
  const held = new Promise<void>((resolve) => (answer = resolve))
  await page.route('**/api/v1/spaces/**', async (route) => {
    if (route.request().method() !== 'GET') await held
    await route.continue()
  })
  const add = page.getByRole('textbox', { name: 'Add a task' })
  await add.fill('Buy milk')
  await add.press('Enter')
  await page.getByRole('button', { name: 'Workspace', exact: true }).first().click()
  await expect(add).toBeHidden()
  await openTasks(page)
  const saving = page.getByRole('status').filter({ hasText: 'Saving…' })
  await expect(saving).toBeVisible()
  answer()
  await expect(titles(page, 'To do')).toHaveText(['Alpha', 'Buy milk'])
  await expect(saving).toHaveCount(0)
  await expect(page.getByRole('alert')).toHaveCount(0)
})

test('old done tasks wait behind a button', async ({ page }) => {
  for (let i = 0; i < 12; i++) write(`d${i}/d${i}.md`, task(`Old ${i}`, null, 'done'))
  await expect(titles(page, 'Done')).toHaveCount(10)
  await page.getByRole('button', { name: 'Show all (12)' }).click()
  await expect(titles(page, 'Done')).toHaveCount(12)
})

test.describe('on a phone', () => {
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 }, contextOptions: { reducedMotion: 'no-preference' } })

  test('a task covers the list, and a swipe or the arrow goes back', async ({ page }) => {
    write('a/a.md', task('Alpha', 1000, 'todo', 'Text'))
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

  test('nothing that was typed is lost without a connection', async ({ page }) => {
    write('a/a.md', task('Alpha', 1000, 'todo', 'Text'))
    await expect(titles(page, 'To do')).toHaveText(['Alpha'])
    const offline = () => page.route('**/api/v1/spaces/**', (route) => route.abort())
    const online = () => page.unroute('**/api/v1/spaces/**')
    const add = page.getByRole('textbox', { name: 'Add a task' })
    const alert = page.getByRole('region', { name: 'Tasks', exact: true }).getByRole('alert')

    await offline()
    for (const title of ['Buy milk', 'Call Ana']) {
      await add.fill(title)
      await add.press('Enter')
    }
    await expect(alert).toContainText('Not saved yet.')
    await expect(titles(page, 'To do')).toHaveText(['Alpha', 'Buy milk', 'Call Ana'])
    await shots(page, 'tasks-waiting')
    await online()
    // The owner leaves before anything asked the server again. What was typed is offered once more.
    page.once('dialog', (dialog) => dialog.accept())
    await page.reload()
    await openTasks(page)
    await expect(alert.getByRole('listitem')).toHaveText(['Buy milk', 'Call Ana'])
    await shots(page, 'tasks-not-added')
    await alert.getByRole('button', { name: 'Try again' }).tap()
    await expect.poll(() => existsSync(file('call-ana/call-ana.md')) && existsSync(file('buy-milk/buy-milk.md'))).toBe(true)
    await expect(alert).toBeHidden()
    await expect(titles(page, 'To do')).toHaveText(['Alpha', 'Buy milk', 'Call Ana'])

    await row(page, 'Alpha').tap()
    const title = open(page).getByRole('textbox', { name: 'Title' })
    await expect(description(page)).toContainText('Text')
    await offline()
    await title.fill('Better name')
    await title.press('Enter')
    await expect(open(page).getByRole('alert')).toContainText('Not saved yet.')
    await expect(title).toHaveValue('Better name')
    await shots(page, 'tasks-not-saved')
    await open(page).getByRole('button', { name: /^Status of/ }).tap()
    await page.getByRole('button', { name: 'Doing', exact: true }).tap()
    await expect(open(page).getByRole('button', { name: /^Status of/ })).toHaveText('Doing')
    await page.getByRole('button', { name: 'Back to tasks' }).tap()
    // An agent writes, and the list cannot be asked for again. One message says it all.
    const refused = page.waitForEvent('requestfailed', (request) => request.url().endsWith('/tasks'))
    write('b/b.md', task('Beta', 2000))
    await refused
    await expect(alert).toContainText('Not saved yet.')
    await expect(row(page, 'Better name')).toBeFocused()

    await online()
    await row(page, 'Better name').tap()
    // Nothing has to be done: what waits is tried again after a moment.
    await expect.poll(() => read('a/a.md'), { timeout: 15_000 }).toBe(task('Better name', 1000, 'doing', 'Text'))
    await expect(title).toHaveValue('Better name')
    await expect(open(page).getByRole('alert')).toBeHidden()
  })
})
