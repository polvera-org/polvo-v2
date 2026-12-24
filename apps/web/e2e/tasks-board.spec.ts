import { expect, test, type Page } from '@playwright/test'
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { PASSWORD, shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
let folder: string
type Status = 'todo' | 'doing' | 'done'
const text = (title: string, status: Status, order: number | null) =>
  `---\nstatus: ${status}\n${order === null ? '' : `order: ${order}\n`}---\n# ${title}\n`
const write = (id: string, title: string, status: Status, order: number | null) => {
  mkdirSync(`${folder}/${id}`, { recursive: true })
  writeFileSync(`${folder}/${id}/${id}.md`, text(title, status, order))
}
const read = (id: string) => readFileSync(`${folder}/${id}/${id}.md`, 'utf8')
const files = () => Object.fromEntries(readdirSync(folder).map((id) => [id, read(id)]))
const column = (page: Page, status: Status) => page.locator(`[data-column="${status}"]`)
const cards = (page: Page, status: Status) => column(page, status).locator('.task-name')
const card = (page: Page, title: string) => page.locator('.task-board').getByRole('button', { name: title, exact: true })
const openTasks = (page: Page) => page.getByRole('button', { name: 'Tasks', exact: true }).first().click()
const middle = async (page: Page, title: string) => {
  const { x, y, width, height } = (await card(page, title).boundingBox())!
  return [x + width / 2, y + height / 2] as const
}
const foot = async (page: Page, status: Status) => {
  const { x, y, width, height } = (await column(page, status).boundingBox())!
  return [x + width / 2, y + height - 60] as const
}
const saving = (page: Page) => page.getByRole('status').filter({ hasText: 'Saving…' })
/** Holds the first save of a file until it is let go. */
async function holdSave(page: Page) {
  let release = () => {}
  const held = new Promise<void>((resolve) => (release = resolve))
  let first = true
  await page.route('**/api/v1/spaces/*/file', async (route) => {
    if (first && route.request().method() !== 'GET') {
      first = false
      await held
    }
    await route.continue()
  })
  return () => release()
}
/** A second space, to switch to and back. */
async function addSpace(page: Page) {
  const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
    headers: { Origin: polvo.url },
    data: { root_path: join(polvo.dataDir, 'Other'), name: 'Other' },
  })
  expect(created.ok()).toBe(true)
  await page.reload()
  await openTasks(page)
}
async function switchSpace(page: Page, from: string, to: string) {
  await page.getByRole('button', { name: from, exact: true }).first().click()
  await page.getByRole('menuitem', { name: to }).or(page.getByRole('button', { name: to, exact: true })).first().click()
  await expect(page.getByRole('button', { name: to, exact: true }).first()).toBeVisible()
}
/** What a change of page can be: another page of the space, or another space. */
const aways = [
  {
    name: 'the page was left',
    prepare: async (_: Page) => {},
    leave: (page: Page) => page.getByRole('button', { name: 'Overview', exact: true }).first().click(),
    back: openTasks,
  },
  {
    name: 'another space was shown',
    prepare: addSpace,
    leave: (page: Page) => switchSpace(page, 'My space', 'Other'),
    back: async (page: Page) => {
      await switchSpace(page, 'Other', 'My space')
      await openTasks(page)
    },
  },
]
/** Picks a card up and holds it over a place on the screen. */
async function carry(page: Page, title: string, x: number, y: number) {
  await page.mouse.move(...(await middle(page, title)))
  await page.mouse.down()
  await page.mouse.move(x, y, { steps: 8 })
}
const seed = () => {
  write('a', 'Alpha', 'todo', 1000)
  write('b', 'Beta', 'todo', 2000)
  write('c', 'Gamma', 'todo', 3000)
  write('d', 'Delta', 'doing', 1000)
  write('e', 'Epsilon', 'doing', 2000)
}
const seeded = async (page: Page) => {
  seed()
  await expect(cards(page, 'todo')).toHaveText(['Alpha', 'Beta', 'Gamma'])
  await expect(cards(page, 'doing')).toHaveText(['Delta', 'Epsilon'])
}

test.beforeEach(async ({ page }) => {
  polvo = await startPolvo(4287, 20)
  folder = `${polvo.home}/Polvo/My space/tasks`
  await signIn(page, polvo)
  await skipOnboarding(page)
  await openTasks(page)
})
test.afterEach(async () => {
  await polvo?.stop()
})

test('a card dragged to another column takes its status and its place there', async ({ page }) => {
  await seeded(page)
  const before = files()
  const [x, y] = await middle(page, 'Epsilon')
  await carry(page, 'Beta', x, y)
  // The others have made room, and nothing is saved yet.
  await expect.poll(async () => (await middle(page, 'Epsilon'))[1]).toBeGreaterThan(y + 40)
  expect(files()).toEqual(before)
  await page.mouse.up()
  await expect(cards(page, 'doing')).toHaveText(['Delta', 'Beta', 'Epsilon'])
  await expect(cards(page, 'todo')).toHaveText(['Alpha', 'Gamma'])
  await expect.poll(files).toEqual({ ...before, b: text('Beta', 'doing', 1500) })
  // The release was no click.
  await expect(page.getByRole('region', { name: 'Task', exact: true })).toHaveCount(0)
  await card(page, 'Beta').click()
  await expect(page.getByRole('region', { name: 'Task', exact: true })).toBeVisible()
  await shots(page, 'tasks-board')
})

test('a card goes to an empty column, and to the top of done', async ({ page }) => {
  write('a', 'Alpha', 'todo', 1000)
  write('b', 'Beta', 'done', null)
  await expect(cards(page, 'done')).toHaveText(['Beta'])
  await carry(page, 'Alpha', ...(await foot(page, 'doing')))
  await page.mouse.up()
  await expect.poll(() => read('a')).toBe(text('Alpha', 'doing', 1000))
  await carry(page, 'Alpha', ...(await foot(page, 'done')))
  await page.mouse.up()
  await expect(cards(page, 'done')).toHaveText(['Alpha', 'Beta'])
  await expect.poll(() => read('a')).toBe(text('Alpha', 'done', null))
})

test('Escape puts a card back', async ({ page }) => {
  await seeded(page)
  const before = files()
  await carry(page, 'Alpha', ...(await middle(page, 'Epsilon')))
  await page.keyboard.press('Escape')
  await expect(card(page, 'Alpha')).toBeFocused()
  await page.mouse.up()
  expect(await page.evaluate(() => getSelection()!.toString())).toBe('')
  await expect(cards(page, 'todo')).toHaveText(['Alpha', 'Beta', 'Gamma'])
  await expect(page.locator('.task-picture')).toHaveCount(0)
  await page.waitForTimeout(300)
  expect(files()).toEqual(before)
})

test('what an agent changes during a drag shows after it', async ({ page }) => {
  await seeded(page)
  const [x, y] = await middle(page, 'Beta')
  await carry(page, 'Gamma', x, y)
  write('f', 'Zeta', 'todo', 500)
  write('d', 'Delta', 'done', null)
  await page.waitForTimeout(600)
  await expect(cards(page, 'todo')).toHaveText(['Alpha', 'Beta', 'Gamma'])
  await page.mouse.up()
  await expect(cards(page, 'todo')).toHaveText(['Zeta', 'Alpha', 'Gamma', 'Beta'])
  await expect(cards(page, 'done')).toHaveText(['Delta'])
  await expect.poll(() => read('c')).toBe(text('Gamma', 'todo', 1500))
})

test('a drop that cannot be saved goes back, and says so', async ({ page }) => {
  await seeded(page)
  const before = files()
  const alert = page.getByRole('region', { name: 'Tasks', exact: true }).getByRole('alert')
  let answer = () => {}
  const held = new Promise<void>((resolve) => (answer = resolve))
  await page.route('**/api/v1/spaces/**', async (route) => {
    await held
    await route.fulfill({ status: 500, json: { v: 1, error: { code: 'internal_error', message: 'The disk is full.' } } })
  })
  await carry(page, 'Beta', ...(await middle(page, 'Epsilon')))
  await page.mouse.up()
  await expect(cards(page, 'doing')).toHaveText(['Delta', 'Beta', 'Epsilon'])
  await expect(page.getByRole('status').filter({ hasText: 'Saving…' })).toBeVisible()
  await page.getByRole('button', { name: 'Overview', exact: true }).first().click()
  answer()
  // Said where the person is, and still on Tasks afterwards.
  await expect(page.getByRole('alert').filter({ hasText: 'A task change in My space was not saved. The disk is full.' })).toBeVisible()
  await openTasks(page)
  await expect(alert).toHaveText('Not saved. The disk is full.')
  await expect(cards(page, 'todo')).toHaveText(['Alpha', 'Beta', 'Gamma'])
  await expect(cards(page, 'doing')).toHaveText(['Delta', 'Epsilon'])
  expect(files()).toEqual(before)

  const add = page.getByRole('textbox', { name: 'Add a task' })
  await add.fill('Buy milk')
  await add.press('Enter')
  await expect(alert.getByRole('listitem')).toHaveText(['Buy milk'])
  await expect(alert).toHaveCount(2)
  await expect(cards(page, 'todo')).toHaveText(['Alpha', 'Beta', 'Gamma'])
  await shots(page, 'tasks-board-not-added')
  await page.unroute('**/api/v1/spaces/**')
  await alert.getByRole('button', { name: 'Try again' }).click()
  await expect(cards(page, 'todo')).toHaveText(['Alpha', 'Beta', 'Gamma', 'Buy milk'])
  // Another change was saved, and this one still is not.
  await expect(alert).toHaveText(['Not saved. The disk is full.'])

  await carry(page, 'Beta', ...(await middle(page, 'Epsilon')))
  await page.mouse.up()
  await expect.poll(() => read('b')).toBe(text('Beta', 'doing', 1500))
  await expect(alert).toHaveCount(0)
})

test('a long column scrolls at its edge', async ({ page }) => {
  for (let i = 0; i < 25; i++) write(`t${i}`, `Task ${i}`, 'todo', 1000 * (i + 1))
  await expect(cards(page, 'todo')).toHaveCount(25)
  const { y, height } = (await column(page, 'todo').boundingBox())!
  const [x] = await middle(page, 'Task 0')
  await carry(page, 'Task 0', x, y + height - 10)
  const area = column(page, 'todo').locator('.task-column')
  await expect.poll(() => area.evaluate((el) => el.scrollHeight - el.clientHeight - el.scrollTop)).toBeLessThan(2)
  await page.mouse.up()
  await expect(cards(page, 'todo').last()).toHaveText('Task 0')
  await expect.poll(() => read('t0')).toBe(text('Task 0', 'todo', 26000))
})

test('many quick drags leave the files as the board is', async ({ page }) => {
  // Each move is saved after the one before it, and a busy machine takes a while for twenty.
  test.slow()
  await seeded(page)
  const names = ['Alpha', 'Beta', 'Gamma', 'Delta', 'Epsilon']
  const middles = await Promise.all(
    (['todo', 'doing', 'done'] as const).map(async (status) => {
      const { x, width } = (await column(page, status).boundingBox())!
      return x + width / 2
    }),
  )
  for (let i = 0; i < 20; i++) {
    await carry(page, names[(i * 3) % 5], middles[(i * 7 + (i >> 2)) % 3], 170 + ((i * 97) % 300))
    await page.mouse.up()
  }
  const board = async () => ({
    todo: await cards(page, 'todo').allTextContents(),
    doing: await cards(page, 'doing').allTextContents(),
    done: (await cards(page, 'done').allTextContents()).sort(),
  })
  const shown = await board()
  await expect(saving(page)).toHaveCount(0, { timeout: 60_000 })
  const saved = () => {
    const tasks = Object.values(files()).map((file) => ({
      title: /^# (.*)/m.exec(file)![1],
      status: /status: (.*)/.exec(file)![1],
      order: Number(/order: (.*)/.exec(file)?.[1]),
    }))
    const of = (status: Status) =>
      tasks
        .filter((task) => task.status === status)
        .sort((a, b) => a.order - b.order)
        .map(({ title }) => title)
    return { todo: of('todo'), doing: of('doing'), done: of('done').sort() }
  }
  expect(saved()).toEqual(shown)
  await page.reload()
  await openTasks(page)
  await expect(cards(page, 'todo')).toHaveText(shown.todo)
  await expect(cards(page, 'doing')).toHaveText(shown.doing)
})

for (const away of aways) {
  test(`a move waits for the ones before it, also after ${away.name}`, async ({ page }) => {
    // A second space takes its time on a busy machine.
    test.slow()
    await away.prepare(page)
    await seeded(page)
    const release = await holdSave(page)
    await carry(page, 'Alpha', ...(await foot(page, 'doing')))
    await page.mouse.up()
    await carry(page, 'Beta', ...(await foot(page, 'doing')))
    await page.mouse.up()
    await away.leave(page)
    await away.back(page)
    await expect(cards(page, 'doing')).toHaveText(['Delta', 'Epsilon', 'Alpha', 'Beta'])
    await expect(saving(page)).toBeVisible()
    await carry(page, 'Beta', ...(await foot(page, 'done')))
    await page.mouse.up()
    // Time for a save that does not wait.
    await page.waitForTimeout(500)
    release()
    await expect(saving(page)).toHaveCount(0)
    expect(read('a')).toBe(text('Alpha', 'doing', 3000))
    expect(read('b')).toBe(text('Beta', 'done', null))
    await expect(cards(page, 'done')).toHaveText(['Beta'])
  })

  test(`the browser asks before a reload that would lose a move, after ${away.name}`, async ({ page }) => {
    // A second space takes its time on a busy machine.
    test.slow()
    await away.prepare(page)
    await seeded(page)
    const release = await holdSave(page)
    await carry(page, 'Alpha', ...(await foot(page, 'doing')))
    await page.mouse.up()
    await away.leave(page)
    const asked = page.waitForEvent('dialog')
    void page.evaluate(() => location.reload())
    const dialog = await asked
    expect(dialog.type()).toBe('beforeunload')
    await dialog.dismiss()
    release()
    await expect.poll(() => read('a')).toBe(text('Alpha', 'doing', 3000))
    await away.back(page)
    await expect(saving(page)).toHaveCount(0)
    // Nothing is left to lose: a question now would fail the test.
    page.on('dialog', (dialog) => {
      throw new Error(`Asked: ${dialog.type()}`)
    })
    await page.reload()
    await openTasks(page)
    await expect(cards(page, 'doing')).toHaveText(['Delta', 'Epsilon', 'Alpha'])
  })
}

test('moves made without a connection are marked, and saved when it is back', async ({ page }) => {
  await addSpace(page)
  await seeded(page)
  const before = files()
  await page.route('**/api/v1/spaces/*/file', (route) => (route.request().method() === 'PUT' ? route.abort() : route.continue()))
  await carry(page, 'Alpha', ...(await foot(page, 'doing')))
  await page.mouse.up()
  await carry(page, 'Beta', ...(await foot(page, 'doing')))
  await page.mouse.up()
  const tasks = page.getByRole('region', { name: 'Tasks', exact: true })
  await expect(tasks.getByRole('alert')).toContainText('Not saved yet. Polvo cannot be reached.')
  await expect(cards(page, 'doing')).toHaveText(['Delta', 'Epsilon', 'Alpha', 'Beta'])
  await expect(column(page, 'doing').locator('li', { hasText: 'Not saved' }).locator('.task-name')).toHaveText(['Alpha', 'Beta'])
  await expect(saving(page)).toHaveCount(0)
  expect(files()).toEqual(before)
  await shots(page, 'tasks-board-waiting')

  // Said where the person is.
  await switchSpace(page, 'My space', 'Other')
  const notice = page.getByRole('alert').filter({ hasText: 'Task changes in My space are not saved yet.' })
  await expect(notice).toBeVisible()
  await shots(page, 'tasks-notice')

  await page.unroute('**/api/v1/spaces/*/file')
  // Nothing has to be done: what waits is tried again, also for a space that is not shown.
  await expect.poll(() => read('b'), { timeout: 15_000 }).toBe(text('Beta', 'doing', 4000))
  expect(read('a')).toBe(text('Alpha', 'doing', 3000))
  await expect(notice).toHaveCount(0)
  await switchSpace(page, 'Other', 'My space')
  await openTasks(page)
  await expect(page.getByText('Not saved')).toHaveCount(0)
  await expect(cards(page, 'doing')).toHaveText(['Delta', 'Epsilon', 'Alpha', 'Beta'])
})

test('a list that did not load is loaded again when Tasks opens', async ({ page }) => {
  await seeded(page)
  let fail = true
  await page.route('**/api/v1/spaces/*/tasks', (route) => (fail ? route.abort() : route.continue()))
  const failed = page.waitForEvent('requestfailed')
  await page.reload()
  await failed
  await expect(page.getByRole('button', { name: 'Tasks', exact: true }).first()).toBeVisible()
  // The stream asks once more as it opens.
  await page.waitForTimeout(1000)
  fail = false
  await openTasks(page)
  await expect(cards(page, 'todo')).toHaveText(['Alpha', 'Beta', 'Gamma'])
})

test('signing out says what is not saved, and sends none of it later', async ({ page }) => {
  await seeded(page)
  const before = files()
  // Holds the read that comes before the first write.
  let release = () => {}
  const held = new Promise<void>((resolve) => (release = resolve))
  let first = true
  await page.route('**/api/v1/spaces/*/file?*', async (route) => {
    if (first && route.request().url().includes('a%2Fa.md')) {
      first = false
      await held
    }
    await route.continue()
  })
  const writes: string[] = []
  page.on('request', (request) => {
    if (request.url().endsWith('/file') && request.method() === 'PUT') writes.push(request.url())
  })
  await carry(page, 'Alpha', ...(await foot(page, 'doing')))
  await page.mouse.up()
  await carry(page, 'Beta', ...(await foot(page, 'doing')))
  await page.mouse.up()
  await page.getByRole('button', { name: 'Settings', exact: true }).first().click()
  await page.getByRole('button', { name: 'Account', exact: true }).click()
  await page.getByRole('button', { name: 'Sign out', exact: true }).click()
  await expect(page.getByRole('alert')).toHaveText('2 task changes are not saved yet. Signing out drops them.')
  await shots(page, 'tasks-sign-out')
  await page.getByRole('button', { name: 'Sign out anyway' }).click()
  await page.getByLabel('Password', { exact: true }).fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign in' }).click()
  release()
  await openTasks(page)
  await expect(cards(page, 'todo')).toHaveText(['Alpha', 'Beta', 'Gamma'])
  expect(writes).toEqual([])
  expect(files()).toEqual(before)
})

test('the keyboard moves cards, and the focus goes with them', async ({ page }) => {
  await seeded(page)
  const before = files()
  const said = page.locator('.task-moved')
  await card(page, 'Alpha').focus()
  await page.keyboard.press('Alt+ArrowDown')
  await expect(said).toHaveText('Alpha, To do, 2 of 3')
  await expect.poll(files).toEqual({ ...before, a: text('Alpha', 'todo', 2500) })
  await page.keyboard.press('Alt+ArrowRight')
  await expect(said).toHaveText('Alpha, Doing, 3 of 3')
  await expect(card(page, 'Alpha')).toBeFocused()
  await page.keyboard.press('Alt+ArrowRight')
  await expect(said).toHaveText('Alpha, Done, 1 of 1')
  await page.keyboard.press('Alt+ArrowRight')
  await page.keyboard.press('Alt+ArrowLeft')
  await expect(cards(page, 'doing')).toHaveText(['Delta', 'Epsilon', 'Alpha'])
  await expect(card(page, 'Alpha')).toBeFocused()
  await expect.poll(() => read('a')).toBe(text('Alpha', 'doing', 3000))
})

test('search finds a task by its title, and not its own files', async ({ page }) => {
  write('fix-login', 'Fix the login', 'todo', 1000)
  writeFileSync(`${folder}/fix-login/comments.jsonl`, '{"by":"polvo","text":"Hi"}\n')
  writeFileSync(`${folder}/fix-login/research.md`, '# Research\n')
  await expect(cards(page, 'todo')).toHaveText(['Fix the login'])
  await page.getByRole('button', { name: 'Workspace', exact: true }).first().click()
  const finder = page.getByTestId('find-anything')
  await page.keyboard.press('ControlOrMeta+k')
  const field = finder.getByRole('combobox', { name: 'Find anything' })
  await field.fill('fix-login')
  await expect(finder.getByRole('group', { name: 'Files' }).getByRole('option')).toHaveText(['research.mdtasks/fix-login'])
  for (let i = 0; i < 9; i++) write(`news-${i}`, `News ${i}`, 'done', null)
  await page.keyboard.press('Escape')
  await page.keyboard.press('ControlOrMeta+k')
  await field.fill('news ')
  const found = finder.getByRole('group', { name: 'Tasks' })
  await expect(found.getByRole('option')).toHaveCount(8)
  await expect(found.getByText('1 more. Type more to narrow them down.')).toBeVisible()
  await field.fill('the login')
  await expect(finder.getByRole('group', { name: 'Tasks' }).getByRole('option')).toHaveText(['Fix the login'])
  await shots(page, 'tasks-search')
  await field.press('Enter')
  await expect(page.getByRole('region', { name: 'Task', exact: true }).getByRole('textbox', { name: 'Title' })).toHaveValue(
    'Fix the login',
  )
})

test.describe('with motion', () => {
  test.use({ contextOptions: { reducedMotion: 'no-preference' } })

  for (const view of ['Board', 'List'])
    test(`${view}: an open task that covers the others stays while they change`, async ({ page }) => {
      const errors: Error[] = []
      page.on('pageerror', (error) => errors.push(error))
      await page.setViewportSize({ width: 1440, height: 800 })
      await seeded(page)
      await page.getByRole('button', { name: view, exact: true }).click()
      const names = page.locator('.tasks-col .task-name')
      await names.filter({ hasText: 'Alpha' }).click()
      const task = page.getByRole('region', { name: 'Task', exact: true })
      await expect(task).toBeVisible()
      await page.setViewportSize({ width: 800, height: 800 })
      await expect(names.first()).toBeHidden()

      await task.getByRole('textbox', { name: 'Description' }).click()
      await page.keyboard.type('Typed')
      await expect.poll(() => read('a')).toContain('Typed')
      await task.getByRole('button', { name: /^Status of/ }).click()
      await page.getByRole('button', { name: 'Doing', exact: true }).last().click()
      await expect.poll(() => read('a')).toContain('status: doing')
      write('c', 'Gamma', 'doing', 500)
      const order = view === 'Board' ? ['Beta', 'Gamma', 'Delta', 'Epsilon', 'Alpha'] : ['Gamma', 'Delta', 'Epsilon', 'Alpha', 'Beta']
      await expect(names).toHaveText(order)
      await expect(task).toBeVisible()

      // The others are where they belong at once.
      await task.getByRole('button', { name: 'Close task' }).click()
      const moving = await page.evaluate(() =>
        document.getAnimations().filter(({ effect }) => (effect as KeyframeEffect).target?.closest('[data-task], .task-picture')).length,
      )
      expect(moving).toBe(0)
      await expect(names.first()).toBeVisible()
      write('b', 'Beta', 'doing', 100)
      await expect(names.first()).toHaveText('Beta')
      await expect(page.locator('.task-picture')).toHaveCount(0)
      expect(errors).toEqual([])
    })

  /** Notes where each card is seen, in every frame. */
  const watch = (page: Page) =>
    page.evaluate(() => {
      const seen: Record<string, number[][]> = {}
      Object.assign(window, { seen })
      const look = () => {
        for (const card of document.querySelectorAll('.task-board li')) {
          if (getComputedStyle(card).opacity === '0') continue
          const { left, top } = card.getBoundingClientRect()
          ;(seen[card.querySelector('.task-name')!.textContent!] ??= []).push([left, top])
        }
        requestAnimationFrame(look)
      }
      look()
    })
  const places = (page: Page) =>
    page.evaluate(() => (window as unknown as { seen: Record<string, number[][]> }).seen)

  test('a card settles from where it was let go, and no other card jumps', async ({ page }) => {
    await seeded(page)
    const [x, y] = await middle(page, 'Epsilon')
    await carry(page, 'Beta', x + 30, y - 12)
    await page.waitForTimeout(300)
    await watch(page)
    await page.waitForTimeout(100)
    await page.mouse.up()
    await page.waitForTimeout(900)
    const seen = await places(page)
    const spread = (places: number[][], axis: number) => {
      const all = places.map((place) => place[axis])
      return Math.max(...all) - Math.min(...all)
    }
    for (const title of ['Alpha', 'Gamma', 'Delta', 'Epsilon']) {
      expect(spread(seen[title], 0) + spread(seen[title], 1), title).toBeLessThan(1)
    }
    // On its way it only comes nearer, and it is seen in every frame.
    const lefts = seen.Beta.map(([left]) => left)
    expect(seen.Beta.length).toBe(seen.Alpha.length)
    expect(lefts).toEqual([...lefts].sort((a, b) => b - a))
    expect(lefts[0] - lefts.at(-1)!).toBeGreaterThan(20)
  })

  test('a card that moves again on its way goes on from where it is', async ({ page }) => {
    await seeded(page)
    await card(page, 'Alpha').focus()
    await watch(page)
    await page.waitForTimeout(100)
    await page.keyboard.press('Alt+ArrowRight')
    await page.waitForTimeout(50)
    await page.keyboard.press('Alt+ArrowRight')
    await expect(cards(page, 'done')).toHaveText(['Alpha'])
    await page.waitForTimeout(900)
    const { Alpha, Beta } = await places(page)
    expect(Alpha.length).toBe(Beta.length)
    const lefts = Alpha.map(([left]) => left)
    expect(lefts).toEqual([...lefts].sort((a, b) => a - b))
  })
})

test.describe('on a phone', () => {
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } })

  test('one column at a time, and only the handle drags', async ({ page }) => {
    seed()
    await page.getByRole('button', { name: 'Board', exact: true }).tap()
    await expect(cards(page, 'todo')).toHaveText(['Alpha', 'Beta', 'Gamma'])
    const before = files()
    const cdp = await page.context().newCDPSession(page)
    const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', x = 0, y = 0) =>
      cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y }] })
    const slide = async ([x, y]: readonly [number, number], dx: number, dy: number) => {
      await touch('touchStart', x, y)
      for (let i = 1; i <= 12; i++) {
        await touch('touchMove', x + (dx * i) / 12, y + (dy * i) / 12)
        await page.waitForTimeout(8)
      }
      await page.waitForTimeout(150)
      await touch('touchEnd')
    }
    const handle = async (title: string) => {
      const { x, y, width, height } = (await page.locator('.task-board li', { hasText: title }).getByRole('button', { name: /^Actions for/ }).boundingBox())!
      expect(width).toBeGreaterThanOrEqual(44)
      expect(height).toBeGreaterThanOrEqual(44)
      return [x + width / 2, y + height / 2] as const
    }
    // A finger on the card itself moves nothing.
    await slide(await middle(page, 'Alpha'), 0, 150)
    // From the handle it is no swipe for a drawer, to either side.
    await slide(await handle('Alpha'), -200, 0)
    await expect(page.locator('.nav')).toHaveAttribute('inert', '')
    await expect(cards(page, 'todo')).toHaveText(['Alpha', 'Beta', 'Gamma'])
    expect(files()).toEqual(before)

    await slide(await handle('Gamma'), 0, -160)
    await expect(cards(page, 'todo')).toHaveText(['Gamma', 'Alpha', 'Beta'])
    await expect.poll(files).toEqual({ ...before, c: text('Gamma', 'todo', 0) })
    await shots(page, 'tasks-board-phone')
    // A tap on the handle opens the actions, and a drag does not.
    const top = page.getByRole('button', { name: 'Move to top', exact: true })
    await expect(top).toBeHidden()
    await page.getByRole('button', { name: 'Actions for Beta' }).tap()
    await top.tap()
    await expect(cards(page, 'todo')).toHaveText(['Beta', 'Gamma', 'Alpha'])

    await page.getByRole('button', { name: 'Doing, 2' }).tap()
    await expect(cards(page, 'doing')).toHaveText(['Delta', 'Epsilon'])
    await expect(column(page, 'todo')).toHaveCount(0)
    await slide([80, 600], 250, 0)
    await expect(page.locator('.nav')).not.toHaveAttribute('inert')
  })
})
