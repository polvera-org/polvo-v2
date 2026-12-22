import { chmodSync, existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, startPolvo, type Polvo } from './polvo'

test.describe.serial('Deleting skills in Settings', () => {
  let polvo: Polvo
  let page: Page
  let spaceId = ''
  let root = ''
  const folder = (name: string) => join(root, 'skills', name)
  const row = (name: string) => page.getByRole('button', { name: `Delete ${name}`, exact: true })
  const sheet = (name: string) => page.getByRole('dialog', { name: `Delete ${name}?` })
  const confirm = (name: string) => sheet(name).getByRole('button', { name: 'Delete skill' }).click()

  /** Writes a file of a skill through the API, as an agent would. */
  async function write(path: string, text: string) {
    const res = await page.request.post(`${polvo.url}/api/v1/spaces/${spaceId}/file`, {
      headers: { Origin: polvo.url },
      data: { root: 'skills', path, text },
    })
    expect(res.ok(), await res.text()).toBe(true)
  }
  const skillText = (name: string) => `---\nname: ${name}\ndescription: Test\n---\n\nBe careful.\n`
  const assigned = async () => {
    const space = await (await page.request.get(`${polvo.url}/api/v1/spaces/${spaceId}`)).json()
    return (space.agents as { skills: string[] }[]).flatMap((a) => a.skills)
  }
  async function openSkills() {
    await page.reload()
    await page.getByRole('button', { name: 'Settings', exact: true }).click()
    await page.getByRole('button', { name: 'Skills', exact: true }).click()
  }

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4234, 40)
    root = join(polvo.dataDir, 'space')
    page = await (await browser.newContext({ viewport: { width: 1300, height: 900 } })).newPage()
    await signIn(page, polvo)
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { root_path: root, name: 'My space' },
    })
    expect(created.ok()).toBe(true)
    spaceId = (await created.json()).id
  })

  test.afterAll(async () => {
    // A test that failed halfway may have left a folder that cannot be written.
    if (existsSync(folder('locked'))) chmodSync(folder('locked'), 0o755)
    await page?.context().close()
    await polvo?.stop()
  })

  test('the editor of a skill changes only what the user edits', async () => {
    const body = [
      '# Tidy   ',
      'See [[Other Note]] and snake_case.\n',
      '<!-- keep this -->\n',
      '|a|b|\n|-|-|\n|1|[[Other Note\\|words]]|\n',
      '* one\n* two\n\n\n- [ ] task\n',
      'Last words.\n',
    ].join('\n')
    const text = `---\nname: tidy\ndescription: Test\n---\n\n${body}`
    await write('tidy/SKILL.md', text)
    const bodyOnDisk = () => readFileSync(join(folder('tidy'), 'SKILL.md'), 'utf8').split('\n---\n\n')[1]
    await openSkills()
    await page.getByRole('button', { name: /^tidy Test/ }).click()
    const editor = page.getByRole('textbox', { name: 'Skill instructions' })
    await expect(editor.locator('pre')).toHaveText('<!-- keep this -->')
    await shots(page, 'skill-editor')

    // Both ways to edit show the same text, and looking at them changes nothing.
    await page.getByRole('button', { name: 'Markdown', exact: true }).click()
    await expect(page.getByRole('textbox', { name: 'Skill instructions Markdown' })).toHaveValue(body)
    await page.getByRole('button', { name: 'Visual', exact: true }).click()

    // The menu of a table opens over the sheet, and Escape closes only the menu.
    await editor.getByRole('cell', { name: '1', exact: true }).click()
    await page.getByRole('button', { name: 'Table actions' }).click()
    await page.getByRole('button', { name: 'Delete row' }).click({ trial: true })
    await page.keyboard.press('Escape')
    await expect(page.getByRole('button', { name: 'Delete row' })).toBeHidden()

    await editor.getByText('Last words.').click()
    await page.keyboard.press('End')
    await page.keyboard.type(' More.')
    await page.getByRole('button', { name: 'Save skill' }).click()
    await expect.poll(bodyOnDisk).toBe(body.replace('Last words.', 'Last words. More.'))
  })

  test('deleting an assigned skill asks first, unassigns it and removes its files', async () => {
    await openSkills()
    expect(await assigned()).toContain('starter')
    await shots(page, 'settings-skills')
    await row('Starter').click()
    await expect(sheet('Starter')).toContainText('unassigns it from 1 agent')
    await shots(page, 'settings-skills-delete')
    await sheet('Starter').getByRole('button', { name: 'Cancel' }).click()
    expect(existsSync(join(folder('starter'), 'SKILL.md'))).toBe(true)

    await row('Starter').click()
    await confirm('Starter')
    await expect(sheet('Starter')).toHaveCount(0)
    await expect(row('Starter')).toHaveCount(0)
    expect(existsSync(join(folder('starter'), 'SKILL.md'))).toBe(false)
    expect(await assigned()).not.toContain('starter')
  })

  test('only the folder of the skill goes, not one whose name starts the same', async () => {
    for (const name of ['research', 'research-2']) {
      await write(`${name}/SKILL.md`, skillText(name))
      await write(`${name}/references/deep.md`, 'deep\n')
    }
    await openSkills()
    await row('research').click()
    await confirm('research')
    await expect(row('research')).toHaveCount(0)
    await expect(row('research-2')).toBeVisible()
    expect(existsSync(join(folder('research'), 'SKILL.md'))).toBe(false)
    expect(existsSync(join(folder('research'), 'references/deep.md'))).toBe(false)
    expect(existsSync(join(folder('research-2'), 'SKILL.md'))).toBe(true)
    expect(existsSync(join(folder('research-2'), 'references/deep.md'))).toBe(true)
  })

  test('a delete that fails says why and keeps the skill; trying again works', async () => {
    await write('locked/SKILL.md', skillText('locked'))
    await openSkills()
    await expect(row('locked')).toBeVisible()
    chmodSync(folder('locked'), 0o555)
    await row('locked').click()
    await confirm('locked')
    await expect(sheet('locked').getByRole('alert')).not.toBeEmpty()
    expect(existsSync(join(folder('locked'), 'SKILL.md'))).toBe(true)

    chmodSync(folder('locked'), 0o755)
    await confirm('locked')
    await expect(row('locked')).toHaveCount(0)
    expect(existsSync(join(folder('locked'), 'SKILL.md'))).toBe(false)
  })

  test('a skill that cannot be read can be deleted too', async () => {
    await write('broken/SKILL.md', '---\n: : [\n---\n\nBody\n')
    await openSkills()
    await expect(page.getByText('Invalid YAML')).toBeVisible()
    await row('broken').click()
    await confirm('broken')
    await expect(row('broken')).toHaveCount(0)
    expect(existsSync(join(folder('broken'), 'SKILL.md'))).toBe(false)
  })
})
