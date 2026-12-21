import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { PASSWORD, signIn, startPolvo, type Polvo } from './polvo'

let polvo: Polvo

test.beforeAll(async () => {
  polvo = await startPolvo(4205, 40)
})

test.afterAll(async () => {
  await polvo?.stop()
})

test('the settings of a space change its network and name the variable of a credential', async ({ page }) => {
  const spaceDir = join(polvo.dataDir, 'my-space')
  const spaceYaml = () => readFileSync(join(spaceDir, 'space.yaml'), 'utf8')
  const openSettings = () => page.getByRole('button', { name: 'Settings', exact: true }).click()
  await signIn(page, polvo)
  const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
    headers: { Origin: polvo.url },
    data: { root_path: spaceDir, name: 'My space' },
  })
  expect(created.ok()).toBe(true)
  await page.reload()

  await openSettings()
  const network = page.getByRole('switch', { name: 'Network' })
  await expect(network).toBeChecked()
  await expect(network).toHaveAccessibleDescription(/Claude Code and Antigravity need it/)

  await network.click()
  await expect(network).not.toBeChecked()
  expect(spaceYaml()).toContain('network: false')
  await page.reload()
  await openSettings()
  await expect(network).not.toBeChecked()

  await network.press('Space')
  await expect(network).toBeChecked()
  expect(spaceYaml()).not.toContain('network: false')

  // Semantic search is not installed, and says what its install downloads before it starts.
  const wikiSearch = page.getByTestId('wiki-search-setup')
  await expect(wikiSearch.getByRole('button', { name: 'Install semantic search' })).toBeVisible()
  await expect(wikiSearch).toContainText('Downloads 840 MB, takes 610 MB on disk.')

  await page.getByRole('button', { name: 'Credentials', exact: true }).click()
  await page.getByRole('button', { name: 'Add credential' }).click()
  const editor = page.getByRole('dialog')
  await editor.getByRole('textbox', { name: 'Name' }).fill('path')
  await editor.getByRole('textbox', { name: 'Service URL' }).fill('https://api.example.com')
  await editor.getByRole('textbox', { name: 'Secret', exact: true }).fill('made-up-token')
  await editor.getByRole('button', { name: 'Save credential' }).click()
  await expect(editor.getByRole('status')).toContainText('the variable PATH, which Polvo uses')
  await editor.getByRole('textbox', { name: 'Name' }).fill('my-api')
  await editor.getByRole('button', { name: 'Save credential' }).click()
  await expect(page.getByTestId('credentials-panel')).toContainText('MY_API · https://api.example.com')
})

test('a later space gets a model that an account offers, and removing the last account shows that none is left', async ({
  page,
}) => {
  await page.goto(polvo.url)
  await page.getByLabel('Password', { exact: true }).fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign in' }).click()
  const openSettings = () => page.getByRole('button', { name: 'Settings', exact: true }).click()
  await openSettings()
  const added = await page.request.post(`${polvo.url}/api/v1/credentials/providers`, {
    headers: { Origin: polvo.url },
    data: { provider: 'openrouter', alias: 'router', secret: 'made-up' },
  })
  expect(added.ok()).toBe(true)

  await page.getByRole('button', { name: 'My space' }).click()
  await page.getByRole('button', { name: 'Add space' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel('Space name').fill('Later')
  await dialog.getByRole('button', { name: 'Create space' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Later', exact: true })).toBeVisible()
  expect(readFileSync(join(polvo.home, 'Polvo', 'Later', 'space.yaml'), 'utf8')).toContain(
    'default_model: openrouter/auto',
  )

  await openSettings()
  await page.getByRole('button', { name: 'Credentials', exact: true }).click()
  await page.getByRole('button', { name: /OpenRouter/ }).click()
  await dialog.getByRole('button', { name: 'Remove account' }).click()
  await expect(dialog).toHaveCount(0)
  await page.getByRole('button', { name: 'Workspace', exact: true }).click()
  await expect(page.getByRole('button', { name: 'No model connected' })).toBeVisible()
})
