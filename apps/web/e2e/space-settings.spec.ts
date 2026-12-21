import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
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

test('the Git account connects, changes and disconnects in a modal that the Space tab opens', async ({ page }) => {
  await page.goto(polvo.url)
  await page.getByLabel('Password', { exact: true }).fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign in' }).click()
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByRole('button', { name: 'Space', exact: true }).click()
  const space = page.getByTestId('space-git-panel')
  await expect(space).toContainText('Not connected')
  await expect(page.getByTestId('git-sync-status')).toBeVisible()

  // The Space tab opens Credentials with the modal open, and GitHub asks only for the token.
  await space.getByRole('button', { name: 'Connect' }).click()
  const dialog = page.getByRole('dialog', { name: 'Git account' })
  await expect(page.getByRole('button', { name: 'Credentials', exact: true })).toHaveAttribute('aria-current', 'page')
  await expect(dialog.getByRole('link', { name: 'Create a token on GitHub' })).toBeVisible()
  await expect(dialog.getByRole('textbox', { name: 'Git host' })).toBeHidden()
  await dialog.getByLabel('Token').fill('made-up-github-token')
  await dialog.getByRole('button', { name: 'Connect' }).click()
  await expect(dialog).toHaveCount(0)
  const row = page.getByRole('button', { name: /Git account/ })
  await expect(row).toContainText('Connected to github.com')

  // Replace the token with one for another host.
  await row.click()
  await dialog.getByText('Use another Git host').click()
  await dialog.getByRole('textbox', { name: 'Git host' }).fill('gitlab.example.com')
  await dialog.getByRole('textbox', { name: 'Username' }).fill('oauth2')
  await dialog.getByLabel('Token').fill('made-up-gitlab-token')
  await dialog.getByRole('button', { name: 'Replace token' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(row).toContainText('Connected to gitlab.example.com')

  await row.click()
  await expect(dialog.getByRole('textbox', { name: 'Git host' })).toHaveValue('gitlab.example.com')
  await expect(dialog.getByRole('textbox', { name: 'Username' })).toHaveValue('oauth2')
  await dialog.getByRole('button', { name: 'Disconnect' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(row).toContainText('Not connected')
  await page.getByRole('button', { name: 'Space', exact: true }).click()
  await expect(space).toContainText('Not connected')

  // An account that cannot load is not called "Not connected", and its error stays.
  await page.route('**/git-auth', (route) => route.fulfill({ status: 500 }))
  await page.getByRole('button', { name: 'Credentials', exact: true }).click()
  await expect(row).toContainText('Could not load the Git account')
  await expect(row).toBeDisabled()
  await expect(page.getByRole('status').filter({ hasText: 'HTTP 500' })).toBeVisible()
  await page.getByRole('button', { name: 'Space', exact: true }).click()
  await expect(space).toContainText('Could not load the Git account')
  await expect(space).not.toContainText('Not connected')
})

test('removing a project takes it off the list and leaves its folder alone', async ({ page }) => {
  const folder = join(polvo.home, 'notes')
  mkdirSync(folder)
  writeFileSync(join(folder, 'todo.md'), '- one\n')
  await page.goto(polvo.url)
  await page.getByLabel('Password').fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign in' }).click()
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  // Twice: a removed project can be added again.
  for (let i = 0; i < 2; i++) {
    await page.getByRole('button', { name: 'Add project' }).click()
    const sheet = page.getByRole('dialog', { name: 'Add project' })
    await sheet.getByRole('textbox', { name: 'Project folder' }).fill(folder)
    await sheet.getByRole('textbox', { name: 'Project alias' }).fill('notes')
    await sheet.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(sheet).toHaveCount(0)
    await page.getByRole('button', { name: 'Remove', exact: true }).click()
    await expect(page.getByText('No projects yet')).toBeVisible()
    expect(existsSync(join(folder, 'todo.md'))).toBe(true)
  }
})
