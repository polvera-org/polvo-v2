import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { signIn, startPolvo } from './polvo'

const YAML = 'name: Polvo # the main agent\r\ntools: [read, write]\r\n'
const NOTE = '# Note\n\n```html\n<script>alert("hi")</script>\n```\n\n```nonsense\nas it is\n```\n'
const SKILL = '---\nname: starter\ndescription: First steps\n---\n\n# Starter\n'

test('files and code blocks show in colour, and their text stays as it is', async ({ page }) => {
  const polvo = await startPolvo(4247, 40)
  try {
    await signIn(page, polvo)
    const root = join(polvo.dataDir, 'space')
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { root_path: root, name: 'Colours' },
    })
    expect(created.ok()).toBe(true)
    mkdirSync(join(root, 'wiki'), { recursive: true })
    mkdirSync(join(root, 'skills/colours'), { recursive: true })
    writeFileSync(join(root, 'wiki/colours.yaml'), YAML)
    writeFileSync(join(root, 'wiki/colours.md'), NOTE)
    writeFileSync(join(root, 'skills/colours/SKILL.md'), SKILL)
    await page.reload()
    const explorer = page.locator('.explorer')
    const open = async (name: string) => {
      await explorer.getByRole('button', { name, exact: true }).click()
      return page.getByRole('region', { name, exact: true }).getByRole('article')
    }

    const yaml = await open('colours.yaml')
    await expect(yaml.locator('.hljs-attr').first()).toHaveText('name:')
    expect(await yaml.locator('code').evaluate((code) => code.textContent)).toBe(YAML)

    const note = await open('colours.md')
    await expect(note.locator('.hljs-name').first()).toHaveText('script')
    await expect(note.locator('pre').first()).toHaveText('<script>alert("hi")</script>')
    await expect(note.locator('script')).toHaveCount(0)
    await expect(note.locator('pre').last()).toHaveText('as it is')
    await expect(note.locator('pre').last().locator('span')).toHaveCount(0)

    await explorer.getByRole('button', { name: 'Expand Skills', exact: true }).click()
    await explorer.getByRole('button', { name: 'Expand colours', exact: true }).click()
    const skill = await open('SKILL.md')
    await expect(skill.locator('pre')).toHaveText('name: starter\ndescription: First steps')
    await expect(skill.locator('pre .hljs-attr')).toHaveCount(2)
    await expect(skill.getByRole('heading')).toHaveText('Starter')
  } finally {
    await polvo.stop()
  }
})
