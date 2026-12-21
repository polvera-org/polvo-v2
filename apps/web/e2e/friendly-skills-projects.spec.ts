import { execFileSync } from 'node:child_process'
import {
  chmodSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  realpathSync,
  renameSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, startPolvo, useFriendly, type Polvo } from './polvo'

const nav = (page: Page) => page.getByRole('navigation', { name: 'Main' })
const goTo = (page: Page, name: string) => nav(page).getByRole('button', { name, exact: true }).click()
const list = (page: Page, name: string) => page.getByRole('complementary', { name })
const detail = (page: Page) => page.locator('.side-page-main')
/** The row of a page's list, by the name in bold. */
const rowOf = (page: Page, label: string, name: string) =>
  list(page, label)
    .locator('.side-row')
    .filter({ has: page.locator('strong', { hasText: new RegExp(`^${name}$`) }) })
const pane = (page: Page, name: string) => page.getByRole('region', { name, exact: true })

test.describe.serial('Skills and projects pages', () => {
  let polvo: Polvo
  let page: Page
  let spaceId = ''
  let root = ''
  const headers = () => ({ Origin: polvo.url })
  const skillFile = (folder: string, name = 'SKILL.md') => join(root, 'skills', folder, name)

  /** Writes a file of the space through the API, as an agent would. */
  async function seed(path: string, text: string) {
    const [area, ...rest] = path.split('/')
    const res = await page.request.post(`${polvo.url}/api/v1/spaces/${spaceId}/file`, {
      headers: headers(),
      data: { root: area, path: rest.join('/'), text },
    })
    expect(res.ok(), await res.text()).toBe(true)
  }
  const detailOfSpace = async () =>
    (await (await page.request.get(`${polvo.url}/api/v1/spaces/${spaceId}`)).json()) as {
      agents: { id: string; skills: string[] }[]
      projects: { id: string; alias: string; bound: boolean }[]
    }
  const skillText = (name: string, description: string) =>
    `---\nname: ${name}\ndescription: ${description}\n---\n\n# ${name}\n\nBe careful.\n`

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4234, 40)
    root = join(polvo.dataDir, 'space')
    const context = await browser.newContext({
      viewport: { width: 1300, height: 900 },
      permissions: ['clipboard-read', 'clipboard-write'],
    })
    page = await context.newPage()
    await signIn(page, polvo)
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: headers(),
      data: { root_path: root, name: 'Pages' },
    })
    expect(created.ok()).toBe(true)
    spaceId = (await created.json()).id
    await useFriendly(page)
  })

  test.afterAll(async () => {
    // A test that failed halfway may have left a folder that cannot be written.
    for (const folder of ['locked'])
      if (existsSync(join(root, 'skills', folder))) chmodSync(join(root, 'skills', folder), 0o755)
    await page?.context().close()
    await polvo?.stop()
  })

  test('the starter skill is listed and chosen; deleting it unassigns it and removes its folder contents', async () => {
    await goTo(page, 'Skills')
    const starter = rowOf(page, 'Skills', 'Starter')
    await expect(starter).toHaveAttribute('aria-current', 'true')
    await expect(detail(page).getByRole('textbox', { name: 'Name' })).toHaveValue('Starter')
    const before = await detailOfSpace()
    expect(before.agents.flatMap((a) => a.skills)).toContain('starter')
    expect(existsSync(skillFile('starter'))).toBe(true)

    await shots(page, 'skills-starter')
    await page.getByRole('button', { name: 'Delete skill' }).click()
    const sheet = page.getByRole('dialog', { name: 'Delete Starter?' })
    await expect(sheet).toContainText('unassigns it from 1 agent')
    await sheet.getByRole('button', { name: 'Delete skill' }).click()
    await expect(sheet).toHaveCount(0)

    await expect(list(page, 'Skills').locator('.side-row')).toHaveCount(0)
    expect(existsSync(skillFile('starter'))).toBe(false)
    await expect
      .poll(async () => (await detailOfSpace()).agents.flatMap((a) => a.skills))
      .not.toContain('starter')
    await expect(detail(page).getByText('Teach your agents a skill')).toBeVisible()
    await shots(page, 'skills-empty')
  })

  test('a new skill is saved to its folder, assigned, and chosen', async () => {
    await detail(page).getByRole('button', { name: 'Create your first skill' }).click()
    await expect(
      detail(page).getByRole('heading', { name: 'New skill' }).or(detail(page).locator('.detail-title')),
    ).toContainText('New skill')
    await expect(detail(page).getByRole('button', { name: 'Save skill' })).toBeDisabled()
    await detail(page).getByRole('textbox', { name: 'Name' }).fill('Research')
    await detail(page).getByRole('textbox', { name: 'Description' }).fill('When to dig deeper')
    await detail(page)
      .getByRole('button', { name: /^Polvo/ })
      .click()
    await detail(page).getByRole('textbox', { name: 'Skill instructions' }).fill('Read the sources first.')
    await shots(page, 'skills-new')
    await detail(page).getByRole('button', { name: 'Save skill' }).click()

    const row = rowOf(page, 'Skills', 'Research')
    await expect(row).toHaveAttribute('aria-current', 'true')
    await expect(row).toContainText('When to dig deeper')
    await expect(row.locator('.pref-faces')).toHaveAttribute('title', /Polvo/)
    expect(readFileSync(skillFile('research'), 'utf8')).toContain('Read the sources first.')
    await expect(detail(page).locator('.detail-title')).toContainText('Research')
    await expect(detail(page).getByRole('textbox', { name: 'Name' })).toHaveValue('Research')
  })

  test('editing the description and the agents updates the row; Cancel puts the saved values back', async () => {
    await detail(page).getByRole('textbox', { name: 'Description' }).fill('Dig further')
    await detail(page)
      .getByRole('button', { name: /^Polvo/ })
      .click()
    await detail(page).getByRole('button', { name: 'Save skill' }).click()
    const row = rowOf(page, 'Skills', 'Research')
    await expect(row).toContainText('Dig further')
    await expect(row).toContainText('Unassigned')
    await expect
      .poll(async () => (await detailOfSpace()).agents.flatMap((a) => a.skills))
      .not.toContain('research')
    expect(readFileSync(skillFile('research'), 'utf8')).toContain('description: Dig further')

    await detail(page).getByRole('textbox', { name: 'Description' }).fill('Not saved')
    await detail(page).getByRole('button', { name: 'Cancel' }).click()
    await expect(detail(page).getByRole('textbox', { name: 'Description' })).toHaveValue('Dig further')
  })

  test('unsaved edits are still there after another page, and never replace newer text of an agent', async () => {
    const description = detail(page).getByRole('textbox', { name: 'Description' })
    await description.fill('Edited here')
    await goTo(page, 'Projects')
    await goTo(page, 'Skills')
    await expect(description).toHaveValue('Edited here')

    writeFileSync(skillFile('research'), skillText('Research', 'Written by an agent'))
    await expect(rowOf(page, 'Skills', 'Research')).toContainText('Written by an agent')
    await expect(description).toHaveValue('Edited here')
    await detail(page).getByRole('button', { name: 'Save skill' }).click()
    // The file opens with both versions, and the disk keeps the agent's.
    await expect(pane(page, 'SKILL.md').getByRole('alert')).toBeVisible()
    expect(readFileSync(skillFile('research'), 'utf8')).toContain('Written by an agent')
    await page.evaluate(() => {
      for (const key of Object.keys(localStorage))
        if (key.includes('file-draft')) localStorage.removeItem(key)
    })
    await page.reload()

    // Without edits, the form follows the file.
    await goTo(page, 'Skills')
    await expect(description).toHaveValue('Written by an agent')
    writeFileSync(skillFile('research'), skillText('Research', 'Written again'))
    await expect(description).toHaveValue('Written again')
    // Two saves in a row: the second one starts from the revision of the first.
    for (const text of ['First save', 'Second save']) {
      await description.fill(text)
      await detail(page).getByRole('button', { name: 'Save skill' }).click()
      await expect(rowOf(page, 'Skills', 'Research')).toContainText(text)
    }
    expect(readFileSync(skillFile('research'), 'utf8')).toContain('Second save')
  })

  test('the delete question keeps its skill when another one takes the first place', async () => {
    await page.reload()
    await goTo(page, 'Skills')
    await expect(rowOf(page, 'Skills', 'Research')).toHaveAttribute('aria-current', 'true')
    await page.getByRole('button', { name: 'Delete skill' }).click()
    await seed('skills/aaa/SKILL.md', skillText('Aaa', 'Sorts first'))
    await expect(rowOf(page, 'Skills', 'Aaa')).toHaveCount(1)
    await expect(page.getByRole('dialog', { name: 'Delete Research?' })).toBeVisible()
    await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click()
    await expect(rowOf(page, 'Skills', 'Research')).toHaveAttribute('aria-current', 'true')
    rmSync(join(root, 'skills', 'aaa'), { recursive: true })
    await expect(rowOf(page, 'Skills', 'Aaa')).toHaveCount(0)
  })

  test('Open file opens SKILL.md in a tab on Chats, and the tree lists the skill files', async () => {
    await seed('skills/research/checklist.md', '# Checklist\n')
    await page.reload()
    await goTo(page, 'Skills')
    await rowOf(page, 'Skills', 'Research').click()
    const files = detail(page).getByRole('button', { name: 'checklist.md' })
    await expect(files).toBeVisible()
    await expect(detail(page).getByRole('button', { name: 'SKILL.md', exact: true })).toBeVisible()
    await files.click()
    await expect(pane(page, 'checklist.md')).toBeVisible()
    await expect(nav(page).getByRole('button', { name: 'Chats' })).toHaveAttribute('aria-current', 'page')

    await goTo(page, 'Skills')
    await page.getByRole('button', { name: 'Open file' }).click()
    await expect(pane(page, 'SKILL.md')).toBeVisible()
  })

  test('deleting a skill removes its own folder only, not a skill whose name starts the same', async () => {
    await goTo(page, 'Skills')
    await list(page, 'Skills').getByRole('button', { name: 'New skill' }).click()
    await detail(page).getByRole('textbox', { name: 'Name' }).fill('Research 2')
    await detail(page).getByRole('textbox', { name: 'Description' }).fill('The sequel')
    await detail(page).getByRole('textbox', { name: 'Skill instructions' }).fill('Again.')
    await detail(page).getByRole('button', { name: 'Save skill' }).click()
    await expect(rowOf(page, 'Skills', 'Research 2')).toHaveAttribute('aria-current', 'true')
    await seed('skills/research-2/notes.md', 'notes\n')
    await seed('skills/research/references/deep.md', 'deep\n')
    expect(existsSync(skillFile('research-2'))).toBe(true)

    await page.reload()
    await goTo(page, 'Skills')
    await rowOf(page, 'Skills', 'Research').click()
    await expect(detail(page).locator('.detail-title')).toContainText('Research')
    await page.getByRole('button', { name: 'Delete skill' }).click()
    const sheet = page.getByRole('dialog', { name: 'Delete Research?' })
    await expect(sheet).toContainText('This removes the skill and its files')
    await sheet.getByRole('button', { name: 'Delete skill' }).click()
    await expect(sheet).toHaveCount(0)

    // The row is gone, the other skill stays and is the one shown.
    await expect(rowOf(page, 'Skills', 'Research')).toHaveCount(0)
    await expect(rowOf(page, 'Skills', 'Research 2')).toHaveAttribute('aria-current', 'true')
    // On disk: nothing of the deleted skill is left, every file of the other one is.
    expect(existsSync(skillFile('research'))).toBe(false)
    expect(existsSync(skillFile('research', 'checklist.md'))).toBe(false)
    expect(existsSync(skillFile('research', 'references/deep.md'))).toBe(false)
    expect(existsSync(skillFile('research-2'))).toBe(true)
    expect(existsSync(skillFile('research-2', 'notes.md'))).toBe(true)
    expect(readFileSync(skillFile('research-2'), 'utf8')).toContain('Again.')
    // A reload agrees with the disk.
    await page.reload()
    await goTo(page, 'Skills')
    await expect(rowOf(page, 'Skills', 'Research 2')).toBeVisible()
    await expect(rowOf(page, 'Skills', 'Research')).toHaveCount(0)
  })

  test('a delete that fails shows the message and keeps the skill; trying again works', async () => {
    await seed('skills/locked/SKILL.md', skillText('Locked', 'Cannot be removed yet'))
    await seed('skills/locked/notes.md', 'notes\n')
    await page.reload()
    await goTo(page, 'Skills')
    const row = rowOf(page, 'Skills', 'Locked')
    await row.click()
    chmodSync(join(root, 'skills', 'locked'), 0o555)

    await page.getByRole('button', { name: 'Delete skill' }).click()
    const sheet = page.getByRole('dialog', { name: 'Delete Locked?' })
    await sheet.getByRole('button', { name: 'Delete skill' }).click()
    await expect(sheet.getByRole('alert')).toBeVisible()
    await expect(sheet.getByRole('alert')).not.toBeEmpty()
    await shots(page, 'skills-delete-failed')
    await expect(row).toBeVisible()
    expect(existsSync(skillFile('locked'))).toBe(true)
    await sheet.getByRole('button', { name: 'Cancel' }).click()
    await expect(row).toHaveAttribute('aria-current', 'true')
    // Nothing of the skill was lost, and it is still in the list after a reload.
    await page.reload()
    await goTo(page, 'Skills')
    await expect(rowOf(page, 'Skills', 'Locked')).toBeVisible()

    chmodSync(join(root, 'skills', 'locked'), 0o755)
    await rowOf(page, 'Skills', 'Locked').click()
    await page.getByRole('button', { name: 'Delete skill' }).click()
    await page
      .getByRole('dialog', { name: 'Delete Locked?' })
      .getByRole('button', { name: 'Delete skill' })
      .click()
    await expect(rowOf(page, 'Skills', 'Locked')).toHaveCount(0)
    expect(existsSync(skillFile('locked'))).toBe(false)
    expect(existsSync(skillFile('locked', 'notes.md'))).toBe(false)
  })

  test('an imported SKILL.md fills the form of a new skill; one that cannot be read shows how to repair it', async () => {
    await page.getByRole('button', { name: 'Import skill' }).click()
    const sheet = page.getByRole('dialog', { name: 'Import skill' })
    const chooser = page.waitForEvent('filechooser')
    await sheet.getByRole('button', { name: 'Import SKILL.md' }).click()
    await (
      await chooser
    ).setFiles({
      name: 'SKILL.md',
      mimeType: 'text/markdown',
      buffer: Buffer.from(skillText('Imported', 'From a file')),
    })
    await expect(detail(page).getByRole('textbox', { name: 'Name' })).toHaveValue('Imported')
    await detail(page).getByRole('button', { name: 'Save skill' }).click()
    await expect(rowOf(page, 'Skills', 'Imported')).toHaveAttribute('aria-current', 'true')
    expect(readFileSync(skillFile('imported'), 'utf8')).toContain('From a file')

    await seed('skills/broken/SKILL.md', '---\n: : [\n---\n\nBody\n')
    await page.reload()
    await goTo(page, 'Skills')
    const broken = rowOf(page, 'Skills', 'broken')
    await expect(broken).toContainText('Invalid YAML')
    await broken.click()
    await expect(detail(page).getByText('This skill cannot be read')).toBeVisible()
    await detail(page).getByRole('button', { name: 'Open SKILL.md to repair' }).click()
    await expect(pane(page, 'SKILL.md')).toBeVisible()
    await goTo(page, 'Skills')
    await page.getByRole('button', { name: 'Delete skill' }).click()
    await page
      .getByRole('dialog', { name: 'Delete broken?' })
      .getByRole('button', { name: 'Delete skill' })
      .click()
    await expect(broken).toHaveCount(0)
    expect(existsSync(skillFile('broken'))).toBe(false)
  })

  for (const theme of ['light', 'dark'] as const) {
    test(`skills on a phone: the list, a skill, and back (${theme})`, async () => {
      await page.evaluate((value) => (document.documentElement.dataset.theme = value), theme)
      await page.setViewportSize({ width: 390, height: 844 })
      await page.reload()
      await page.getByRole('button', { name: 'Open menu' }).click()
      await goTo(page, 'Skills')
      const row = rowOf(page, 'Skills', 'Imported')
      await expect(row).toBeVisible()
      await expect(detail(page)).toBeHidden()
      await row.click()
      await expect(detail(page).getByRole('textbox', { name: 'Name' })).toHaveValue('Imported')
      expect(
        await page.evaluate(
          () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
        ),
      ).toBe(false)
      await page.getByRole('button', { name: 'Back to skills' }).click()
      await expect(row).toBeVisible()
      await expect(detail(page)).toBeHidden()
      await page.setViewportSize({ width: 1300, height: 900 })
    })
  }

  test('Settings › Skills in the technical layout still opens the sheet editor', async () => {
    await page.evaluate(() => localStorage.removeItem('pv2.layout'))
    await page.reload()
    await page.getByRole('button', { name: 'Settings', exact: true }).click()
    await page.getByRole('button', { name: 'Skills', exact: true }).click()
    await page.locator('.pref-row').filter({ hasText: 'Imported' }).click()
    const sheet = page.getByRole('dialog', { name: 'Edit skill' })
    await expect(sheet.getByRole('textbox', { name: 'Name' })).toHaveValue('Imported')
    await expect(sheet.getByRole('button', { name: 'Save skill' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Delete skill' })).toHaveCount(0)
    await sheet.getByRole('button', { name: 'Cancel' }).click()
    await expect(sheet).toHaveCount(0)
    await useFriendly(page)
  })

  test.describe.serial('projects', () => {
    let repo = ''
    let plain = ''

    test.beforeAll(() => {
      // The server shows the real path of a folder, and /var is a link on macOS.
      const home = realpathSync(polvo.home)
      repo = join(home, 'code', 'app')
      plain = join(home, 'notes')
      mkdirSync(join(repo, 'src'), { recursive: true })
      writeFileSync(join(repo, 'README.md'), '# App\n')
      writeFileSync(join(repo, 'src', 'index.ts'), 'export {}\n')
      const git = (...args: string[]) =>
        execFileSync('git', ['-c', 'user.name=Ana', '-c', 'user.email=ana@example.com', ...args], {
          cwd: repo,
        })
      git('init', '-q', '-b', 'main')
      git('add', '-A')
      git('commit', '-q', '-m', 'Fix login redirect')
      mkdirSync(plain, { recursive: true })
      writeFileSync(join(plain, 'todo.md'), '- one\n')
    })

    async function attach(folder: string, alias: string) {
      await page.getByRole('button', { name: 'Add project' }).first().click()
      const sheet = page.getByRole('dialog', { name: 'Add project' })
      await sheet.getByRole('textbox', { name: 'Project folder' }).fill(folder)
      await sheet.getByRole('textbox', { name: 'Project alias' }).fill(alias)
      await sheet.getByRole('button', { name: 'Add', exact: true }).click()
      await expect(sheet).toHaveCount(0)
    }

    test('with no project the page says how to add one; adding a Git repository shows its facts, files and history', async () => {
      await goTo(page, 'Projects')
      await expect(detail(page).getByText('Bring in some real work')).toBeVisible()
      await shots(page, 'projects-empty')

      await detail(page).getByRole('button', { name: 'Add your first project' }).click()
      const sheet = page.getByRole('dialog', { name: 'Add project' })
      await sheet.getByRole('textbox', { name: 'Project folder' }).fill(repo)
      await sheet.getByRole('textbox', { name: 'Project alias' }).fill('app')
      await sheet.getByRole('button', { name: 'Add', exact: true }).click()

      const row = rowOf(page, 'Projects', 'app')
      await expect(row).toHaveAttribute('aria-current', 'true')
      await expect(row).toContainText(repo)
      const facts = detail(page).locator('.facts')
      await expect(facts).toContainText(repo)
      await expect(facts).toContainText('main')
      await expect(facts).toContainText('Git repository')
      // The history of this project comes from the project's own route.
      await expect(detail(page).getByTestId('history')).toContainText('Fix login redirect')
      await shots(page, 'projects-app')

      await detail(page).getByRole('button', { name: 'src', exact: true }).click()
      await detail(page).getByRole('button', { name: 'README.md', exact: true }).click()
      await expect(pane(page, 'README.md')).toBeVisible()
      await goTo(page, 'Projects')
      await detail(page).getByRole('button', { name: 'index.ts', exact: true }).click()
      await expect(pane(page, 'index.ts')).toBeVisible()
    })

    test('Copy path copies the folder', async () => {
      await goTo(page, 'Projects')
      await page.getByRole('button', { name: 'Copy path' }).click()
      await expect(page.getByRole('button', { name: 'Copied' })).toBeVisible()
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(repo)
    })

    test('a folder that is not a repository is listed in plain words, and one that goes missing says so', async () => {
      await attach(plain, 'notes')
      const row = rowOf(page, 'Projects', 'notes')
      await expect(row).toHaveAttribute('aria-current', 'true')
      await expect(detail(page).locator('.facts')).toContainText('Folder (Polvo keeps its history)')
      await expect(detail(page).getByRole('button', { name: 'todo.md', exact: true })).toBeVisible()
      await expect(detail(page).getByTestId('history')).toBeVisible()

      renameSync(plain, `${plain}-away`)
      await page.reload()
      await goTo(page, 'Projects')
      const missing = rowOf(page, 'Projects', 'notes')
      await expect(missing).toHaveAttribute('data-tone', 'warning')
      await missing.click()
      await expect(detail(page).locator('.pref-warning')).toBeVisible()
      // A project whose folder is gone can still be removed.
      await expect(page.getByRole('button', { name: 'Remove project' })).toBeVisible()
      await expect(detail(page).getByRole('heading', { name: 'History' })).toHaveCount(0)
      await expect(detail(page).getByRole('heading', { name: 'Files' })).toHaveCount(0)
      await shots(page, 'projects-missing')
      renameSync(`${plain}-away`, plain)
    })

    test('Remove asks first, takes the project off the list and leaves its folder and files on disk', async () => {
      await page.reload()
      await goTo(page, 'Projects')
      for (const [alias, folder, file] of [
        ['notes', plain, 'todo.md'],
        ['app', repo, 'README.md'],
      ]) {
        await rowOf(page, 'Projects', alias).click()
        await page.getByRole('button', { name: 'Remove project' }).click()
        const sheet = page.getByRole('dialog', { name: `Remove ${alias}?` })
        await expect(sheet).toContainText('The folder and its files stay where they are')
        await sheet.getByRole('button', { name: 'Cancel' }).click()
        await expect(rowOf(page, 'Projects', alias)).not.toHaveAttribute('data-tone', 'warning')
        await page.getByRole('button', { name: 'Remove project' }).click()
        await sheet.getByRole('button', { name: 'Remove project' }).click()
        await expect(sheet).toHaveCount(0)

        await expect(rowOf(page, 'Projects', alias)).toHaveCount(0)
        expect((await detailOfSpace()).projects.some((p) => p.alias === alias)).toBe(false)
        expect(existsSync(join(folder, file))).toBe(true)
      }
      await shots(page, 'projects-removed')
      expect(readdirSync(repo)).toEqual(expect.arrayContaining(['README.md', 'src', '.git']))
      expect(readFileSync(join(repo, 'src', 'index.ts'), 'utf8')).toBe('export {}\n')

      await attach(repo, 'app')
      await expect(detail(page).getByRole('button', { name: 'README.md', exact: true })).toBeVisible()
      expect((await detailOfSpace()).projects.find((p) => p.alias === 'app')?.bound).toBe(true)
    })

    test('projects on a phone: the list, a project, and back', async () => {
      mkdirSync(join(polvo.home, 'phone'), { recursive: true })
      writeFileSync(join(polvo.home, 'phone', 'a.md'), 'a\n')
      await page.setViewportSize({ width: 390, height: 844 })
      await page.reload()
      await page.getByRole('button', { name: 'Open menu' }).click()
      await goTo(page, 'Projects')
      await page.getByRole('button', { name: 'Add project' }).first().click()
      const sheet = page.getByRole('dialog', { name: 'Add project' })
      await sheet.getByRole('textbox', { name: 'Project folder' }).fill(join(polvo.home, 'phone'))
      await sheet.getByRole('button', { name: 'Add', exact: true }).click()
      await expect(detail(page).locator('.facts')).toBeVisible()
      expect(
        await page.evaluate(
          () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
        ),
      ).toBe(false)
      await page.getByRole('button', { name: 'Back to projects' }).click()
      await expect(detail(page)).toBeHidden()
      await expect(rowOf(page, 'Projects', 'phone')).toBeVisible()
      await shots(page, 'projects-phone')
      await page.setViewportSize({ width: 1300, height: 900 })
    })
  })
})
