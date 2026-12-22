import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
let project = ''

const onDisk = (name: string) => join(project, name)
const pane = (page: Page, name: string) => page.getByRole('region', { name, exact: true })
const editor = (page: Page, name: string) => page.getByRole('textbox', { name: `Edit ${name}` })
const row = (page: Page, name: string) => page.locator('.explorer').getByRole('button', { name, exact: true })
const expand = (page: Page, name: string) => row(page, `Expand ${name}`).click()

async function edit(page: Page, name: string, text: string) {
  await row(page, name).click()
  await pane(page, name).getByRole('button', { name: 'Edit', exact: true }).click()
  await editor(page, name).fill(text)
}

async function screenshots(page: Page, shot: (name: string) => string, name: string) {
  for (const theme of ['light', 'dark']) {
    await page.evaluate((t) => (document.documentElement.dataset.theme = t), theme)
    await page.screenshot({ path: shot(`${name}-${theme}.png`), animations: 'disabled' })
  }
}

/** Keeps the page from hearing about changes, as when someone writes just before a save. */
async function loseEvents(page: Page) {
  await page.route('**/events', (route) => route.abort())
  await page.reload()
}

test.describe.serial('Files that change on disk', () => {
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4207, 40)
    project = mkdtempSync(join(tmpdir(), 'polvo-e2e-project-'))
    mkdirSync(onDisk('.worktrees/fix-login'), { recursive: true })
    writeFileSync(onDisk('.worktrees/fix-login/login.ts'), 'export {}\n')
    for (let i = 10; i < 60; i++) writeFileSync(onDisk(`file-${i}.txt`), `${i}\n`)
    page = await (await browser.newContext({ viewport: { width: 1440, height: 900 } })).newPage()
    await signIn(page, polvo)
    const headers = { Origin: polvo.url }
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers,
      data: { root_path: join(polvo.dataDir, 'space'), name: 'Drafts' },
    })
    const attached = await page.request.post(
      `${polvo.url}/api/v1/spaces/${(await created.json()).id}/projects`,
      { headers, data: { local_path: project, alias: 'app' } },
    )
    expect(attached.ok()).toBe(true)
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
    rmSync(project, { recursive: true, force: true })
  })

  test.afterEach(() => page.unrouteAll())

  test.beforeEach(async () => {
    for (const name of ['one.md', 'two.md']) writeFileSync(onDisk(name), `${name} at first\n`)
    await page.evaluate(() => {
      localStorage.clear()
    })
    await page.reload()
    await expand(page, 'app')
  })

  test('changes from outside show up by themselves, and a draft stays', async ({}, testInfo) => {
    const soon = { timeout: 2000 }
    await edit(page, 'one.md', 'mine\n')
    await row(page, 'two.md').click()
    const two = pane(page, 'two.md').getByRole('article')
    await expect(two).toContainText('two.md at first')

    writeFileSync(onDisk('two.md'), 'two.md from an agent\n')
    await expect(two).toContainText('two.md from an agent', soon)
    writeFileSync(onDisk('new.md'), 'new\n')
    await expect(row(page, 'new.md')).toBeVisible(soon)
    renameSync(onDisk('new.md'), onDisk('moved.md'))
    await expect(row(page, 'moved.md')).toBeVisible(soon)
    await expect(row(page, 'new.md')).toHaveCount(0)
    rmSync(onDisk('moved.md'))
    await expect(row(page, 'moved.md')).toHaveCount(0, soon)

    writeFileSync(onDisk('one.md'), 'theirs\n')
    await page.getByRole('tab', { name: 'one.md' }).click()
    await expect(pane(page, 'one.md').getByRole('alert')).toContainText('This file changed on disk.', soon)
    await expect(editor(page, 'one.md')).toHaveValue('mine\n')
    await screenshots(page, (name) => testInfo.outputPath(name), 'live-conflict')
  })

  test('a save is refused after someone else changed the file, and the user chooses', async ({}, testInfo) => {
    await loseEvents(page)
    await edit(page, 'one.md', 'mine\n')
    await edit(page, 'two.md', 'mine too\n')
    writeFileSync(onDisk('one.md'), 'theirs\n')
    writeFileSync(onDisk('two.md'), 'theirs too\n')

    // The save of two.md loads the files again. The draft of one.md keeps its own base revision.
    const two = pane(page, 'two.md')
    await two.getByRole('button', { name: 'Save', exact: true }).click()
    await expect(two.getByRole('alert')).toContainText('This file changed on disk.')
    await expect(editor(page, 'two.md')).toHaveValue('mine too\n')
    expect(readFileSync(onDisk('two.md'), 'utf8')).toBe('theirs too\n')
    await two.getByRole('button', { name: 'Show version on disk' }).click()
    await expect(two.getByRole('alert')).toContainText('theirs too')
    await screenshots(page, (name) => testInfo.outputPath(name), 'conflict')
    await two.getByRole('button', { name: 'Use version on disk' }).click()
    await expect(two.getByRole('article')).toContainText('theirs too')
    await expect(two.getByRole('alert')).toHaveCount(0)

    await page.reload()
    await page.getByRole('tab', { name: 'one.md' }).click()
    const one = pane(page, 'one.md')
    await expect(editor(page, 'one.md')).toHaveValue('mine\n')
    await expect(one.getByRole('button', { name: 'Save', exact: true })).toBeDisabled()
    await one.getByRole('button', { name: 'Save mine' }).click()
    await expect(one.getByRole('article')).toContainText('mine')
    expect(readFileSync(onDisk('one.md'), 'utf8')).toBe('mine\n')
  })

  test('a draft survives a closed tab', async () => {
    await edit(page, 'one.md', 'mine\n')
    const other = await page.context().newPage()
    await other.goto(polvo.url)
    await other.getByRole('tab', { name: 'one.md' }).click()
    await expect(editor(other, 'one.md')).toHaveValue('mine\n')
    // Both tabs show one draft.
    await editor(other, 'one.md').fill('mine, longer\n')
    await expect(editor(page, 'one.md')).toHaveValue('mine, longer\n')
    await other.close()
  })

  test('the draft of a deleted file stays visible and can be saved', async ({}, testInfo) => {
    await loseEvents(page)
    await edit(page, 'one.md', 'still here\n')
    rmSync(onDisk('one.md'))
    await page.reload()

    const one = pane(page, 'one.md')
    await expect(one.getByRole('alert')).toContainText('This file was deleted.')
    await expect(editor(page, 'one.md')).toHaveValue('still here\n')
    await expect(row(page, 'one.md')).toBeVisible()
    await screenshots(page, (name) => testInfo.outputPath(name), 'deleted')
    await one.getByRole('button', { name: 'Save mine' }).click()
    await expect(one.getByRole('article')).toContainText('still here')
    expect(readFileSync(onDisk('one.md'), 'utf8')).toBe('still here\n')

    await one.getByRole('button', { name: 'Edit', exact: true }).click()
    await editor(page, 'one.md').fill('not wanted')
    rmSync(onDisk('one.md'))
    await one.getByRole('button', { name: 'Save', exact: true }).click()
    await one.getByRole('button', { name: 'Discard mine' }).click()
    await expect(row(page, 'one.md')).toHaveCount(0)
    expect(existsSync(onDisk('one.md'))).toBe(false)
  })

  test('text typed during a save stays a draft', async () => {
    await edit(page, 'one.md', 'first\n')
    let finish = () => {}
    const held = new Promise<void>((done) => (finish = done))
    await page.route('**/file', async (route) => {
      await held
      await route.continue()
    })
    const one = pane(page, 'one.md')
    await one.getByRole('button', { name: 'Save', exact: true }).click()
    await editor(page, 'one.md').fill('first and second\n')
    finish()
    await expect.poll(() => readFileSync(onDisk('one.md'), 'utf8')).toBe('first\n')
    await expect(editor(page, 'one.md')).toHaveValue('first and second\n')
    await one.getByRole('button', { name: 'Save', exact: true }).click()
    await expect(one.getByRole('article')).toContainText('first and second')
    expect(readFileSync(onDisk('one.md'), 'utf8')).toBe('first and second\n')
  })

  test('a save changes only the bytes the user typed', async () => {
    const files = {
      // Windows line endings, tabs, spaces at the end of a line, and no line break at the end.
      'windows.txt': 'one\r\ntwo\t2  \r\n\r\nthree',
      'mixed.txt': 'one\r\ntwo\nthree\r\n\r\n',
      'mark.yaml': '\uFEFFone: 1\ntwo:\t2',
    }
    for (const [name, text] of Object.entries(files)) {
      writeFileSync(onDisk(name), text)
      await row(page, name).click()
      const file = pane(page, name)
      await file.getByRole('button', { name: 'Edit', exact: true }).click()
      // The caret is at the start of the text. A letter that is typed and removed leaves no draft.
      const field = editor(page, name)
      await expect(field).toBeFocused()
      const dot = file.getByTitle('Unsaved changes')
      await page.keyboard.type('X')
      await expect(dot).toBeVisible()
      await page.keyboard.press('Backspace')
      await expect(dot).toHaveCount(0)

      await page.keyboard.type('X')
      await page.keyboard.press('ControlOrMeta+a')
      await page.keyboard.press('Delete')
      await page.keyboard.press('ControlOrMeta+z')
      await page.keyboard.press('ControlOrMeta+s')
      await expect(field).toHaveCount(0)
      expect(readFileSync(onDisk(name), 'utf8')).toBe(text.replace('one', 'Xone'))
    }
  })

  test('the text stays where it is when the editor opens, and only Markdown has a preview', async () => {
    const lines = Array.from({ length: 200 }, (_, i) => `${i}:\t${'long words '.repeat(i % 40)}${'x'.repeat(i)}`)
    writeFileSync(onDisk('long.yaml'), lines.join('\n'))
    await row(page, 'long.yaml').click()
    const file = pane(page, 'long.yaml')
    const measure = (el: Element) => {
      const { font, lineHeight, padding, tabSize, whiteSpace, overflowWrap } = getComputedStyle(el)
      const { x, y, width } = el.getBoundingClientRect()
      return { font, lineHeight, padding, tabSize, whiteSpace, overflowWrap, x, y, width, height: el.scrollHeight }
    }
    const view = await file.getByRole('article').evaluate(measure)
    await expect(file.getByRole('group', { name: 'File view' })).toHaveCount(0)
    await file.getByRole('button', { name: 'Edit', exact: true }).click()
    expect(await editor(page, 'long.yaml').evaluate(measure)).toEqual(view)
    expect(await editor(page, 'long.yaml').evaluate((el) => [el.scrollTop, el.scrollWidth - el.clientWidth])).toEqual([
      0, 0,
    ])

    await row(page, 'one.md').click()
    await expect(pane(page, 'one.md').getByRole('group', { name: 'File view' })).toBeVisible()
  })

  test('a file that is not text says so, and cannot be edited', async () => {
    const bytes = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x00, 0xff])
    writeFileSync(onDisk('logo.md'), bytes)
    await row(page, 'logo.md').click()
    const file = pane(page, 'logo.md')
    await expect(file).toContainText("This file can't be shown here")
    await expect(file.getByRole('button')).toHaveCount(0)
    await expect(file.getByRole('textbox')).toHaveCount(0)
    await file.press('ControlOrMeta+s')
    expect(readFileSync(onDisk('logo.md')).equals(bytes)).toBe(true)
  })

  test('a refused save of a skill becomes a draft of its file', async () => {
    const skill = join(polvo.dataDir, 'space/skills/starter/SKILL.md')
    await page.getByRole('button', { name: 'Settings', exact: true }).click()
    await page.getByRole('button', { name: 'Skills', exact: true }).click()
    await page.locator('.pref-row').first().click()
    await page.getByRole('textbox', { name: 'Description' }).fill('My description')
    const theirs = readFileSync(skill, 'utf8') + '\nFrom an agent.\n'
    writeFileSync(skill, theirs)
    await page.getByRole('button', { name: 'Save skill' }).click()

    const file = pane(page, 'SKILL.md')
    await expect(file.getByRole('alert')).toContainText('This file changed on disk.')
    await expect(editor(page, 'SKILL.md')).toHaveValue(/My description/)
    expect(readFileSync(skill, 'utf8')).toBe(theirs)
    await file.getByRole('button', { name: 'Save mine' }).click()
    await expect.poll(() => readFileSync(skill, 'utf8')).toContain('My description')
  })

  test('a reload shows new text and keeps the place, and a failed one keeps everything', async ({}, testInfo) => {
    const tasks = row(page, 'Parallel tasks')
    await expect(tasks).toHaveAttribute('title', 'projects/app/.worktrees')
    await expand(page, 'Parallel tasks')
    await expand(page, 'fix-login')
    await expect(row(page, 'login.ts')).toBeVisible()

    await row(page, 'two.md').click()
    await expect(pane(page, 'two.md').getByRole('article')).toContainText('two.md at first')
    await row(page, 'one.md').click({ modifiers: ['Shift'] })
    const one = pane(page, 'one.md')
    const save = async (text: string) => {
      await one.getByRole('button', { name: 'Edit', exact: true }).click()
      await editor(page, 'one.md').fill(text)
      await one.getByRole('button', { name: 'Save', exact: true }).click()
      await expect(one.getByRole('article')).toContainText(text.trim())
    }
    const tree = page.locator('.side-scroll').last()
    await tree.evaluate((el) => (el.scrollTop = 120))

    writeFileSync(onDisk('two.md'), 'two.md from an agent\n')
    writeFileSync(onDisk('.worktrees/fix-login/new.ts'), 'export {}\n')
    await save('saved\n')
    await expect(pane(page, 'two.md').getByRole('article')).toContainText('two.md from an agent')
    await expect(row(page, 'new.ts')).toHaveCount(1)
    expect(await tree.evaluate((el) => el.scrollTop)).toBe(120)
    await expect(page.locator('.tree-row.chosen')).toHaveText('one.md')
    await tree.evaluate((el) => (el.scrollTop = 0))
    await screenshots(page, (name) => testInfo.outputPath(name), 'parallel-tasks')

    await page.route('**/files', (route) => route.fulfill({ status: 500, body: '' }))
    await save('saved again\n')
    await expect(page.locator('.explorer').getByRole('alert')).toContainText('Could not reload the files.')
    await expect(row(page, 'login.ts')).toBeVisible()
    await expect(pane(page, 'two.md').getByRole('article')).toContainText('two.md from an agent')
    await screenshots(page, (name) => testInfo.outputPath(name), 'failed-reload')
  })
})
