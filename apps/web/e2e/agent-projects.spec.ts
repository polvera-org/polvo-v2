import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, startPolvo, type Polvo } from './polvo'

const settings = async (page: Page, section: string) => {
  await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: 'Settings', exact: true }).click()
  await page
    .getByRole('navigation', { name: 'Settings sections' })
    .getByRole('button', { name: section, exact: true })
    .click()
}
const group = (page: Page, heading: string) =>
  page.locator('.pref-group').filter({ has: page.getByRole('heading', { name: heading, exact: true }) })

test.describe.serial('The projects of an agent', () => {
  let polvo: Polvo
  let page: Page
  let space: string

  const projectsOf = async (id: string): Promise<string[]> => {
    const detail = await (await page.request.get(`${polvo.url}/api/v1/spaces/${space}`)).json()
    return detail.agents.find((agent: { id: string }) => agent.id === id).projects
  }
  const addProject = async (name: string) => {
    mkdirSync(join(polvo.home, name), { recursive: true })
    await group(page, 'Projects').getByRole('button', { name: 'Add project' }).click()
    const sheet = page.getByRole('dialog', { name: 'Add project' })
    await sheet.getByRole('textbox', { name: 'Project folder' }).fill(join(polvo.home, name))
    return sheet
  }

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4372, 40)
    page = await (await browser.newContext({ viewport: { width: 1300, height: 900 } })).newPage()
    await signIn(page, polvo)
    const headers = { Origin: polvo.url }
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers,
      data: { root_path: join(polvo.dataDir, 'my-space'), name: 'My space' },
    })
    expect(created.ok()).toBe(true)
    space = (await created.json()).id
    const agent = await page.request.post(`${polvo.url}/api/v1/spaces/${space}/agents`, {
      headers,
      data: { name: 'Ayan', role: 'Engineer', color: '#8058ef', soul: 'You are Ayan.' },
    })
    expect(agent.ok()).toBe(true)
    await page.reload()
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  test('a space without projects says so, and leads to where they are added', async () => {
    await settings(page, 'Agents')
    const projects = group(page, 'Projects')
    await expect(projects).toContainText('No projects assigned.')
    await projects.getByRole('button', { name: 'Add project' }).click()
    const picker = page.getByRole('dialog', { name: 'Add project' })
    await expect(picker).toContainText('This space has no projects yet.')
    await shots(page, 'agent-projects-none')
    await picker.getByRole('button', { name: 'Manage projects' }).click()
    await expect(page.getByRole('heading', { name: 'Space', exact: true })).toBeVisible()
    await expect(page.getByText('No projects yet')).toBeVisible()
  })

  test('the main agent gets a new project, unless others are chosen', async () => {
    let sheet = await addProject('site')
    const pick = (name: string) => sheet.getByRole('group', { name: 'Assigned agents' }).getByRole('button', { name })
    await expect(pick('Polvo')).toHaveAttribute('aria-pressed', 'true')
    await expect(pick('Ayan')).toHaveAttribute('aria-pressed', 'false')
    await shots(page, 'add-project')
    await sheet.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(sheet).toHaveCount(0)
    expect(await projectsOf('polvo')).toEqual(['site'])
    expect(await projectsOf('ayan')).toEqual([])

    sheet = await addProject('app')
    await pick('Polvo').press('Space')
    await pick('Ayan').press('Space')
    await sheet.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(sheet).toHaveCount(0)
    expect(await projectsOf('polvo')).toEqual(['site'])
    expect(await projectsOf('ayan')).toEqual(['app'])
    await expect(page.locator('.pref-row').filter({ hasText: '/app' }).getByTitle('Ayan', { exact: true })).toBeVisible()
    await shots(page, 'space-projects')
  })

  test('a refused agent keeps the sheet open, and Add tries again', async () => {
    const sheet = await addProject('docs')
    await page.route('**/agents/polvo', (route) =>
      route.fulfill({ status: 500, json: { v: 1, error: { code: 'internal_error', message: 'The disk is full', retry: 'safe' } } }),
    )
    await sheet.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(sheet.getByRole('alert')).toContainText('The disk is full')
    await expect(sheet.getByRole('textbox', { name: 'Project folder' })).toHaveValue(join(polvo.home, 'docs'))
    await shots(page, 'add-project-refused')
    await page.unroute('**/agents/polvo')
    await sheet.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(sheet).toHaveCount(0)
    expect(await projectsOf('polvo')).toEqual(['site', 'docs'])
  })

  test('an agent is given a project and loses it in its settings, and its chat names what it has', async () => {
    await settings(page, 'Agents')
    const projects = group(page, 'Projects')
    await expect(projects.locator('.pref-row')).toHaveCount(2)
    await projects.getByRole('button', { name: 'Add project' }).click()
    const picker = page.getByRole('dialog', { name: 'Add project' })
    await picker.getByRole('textbox', { name: 'Search projects' }).fill('app')
    await picker.getByRole('button', { name: /^app/ }).press('Enter')
    await expect(picker.getByRole('button', { name: /^app/ })).toHaveAttribute('aria-pressed', 'true')
    await picker.getByRole('textbox', { name: 'Search projects' }).fill('')
    await shots(page, 'agent-projects-picker')
    await picker.getByRole('button', { name: 'Done' }).click()
    await projects.getByRole('button', { name: 'Remove docs' }).click()
    await projects.scrollIntoViewIfNeeded()
    await shots(page, 'agent-projects')
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(page.getByText('Saved', { exact: true })).toBeVisible()
    expect(await projectsOf('polvo')).toEqual(['site', 'app'])

    // The chat that was open all along follows, without a reload.
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: 'Workspace', exact: true }).click()
    await expect(chat.getByTestId('context-summary')).toContainText('projects site, app')
    await page.reload()
    await expect(chat.getByTestId('context-summary')).toContainText('projects site, app')
  })

  test('another change to an agent leaves its projects alone', async () => {
    await settings(page, 'Agents')
    await page.getByLabel('Name', { exact: true }).fill('Octo')
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(page.getByText('Saved', { exact: true })).toBeVisible()
    expect(await projectsOf('octo')).toEqual(['site', 'app'])
  })

  test('a project that leaves the space leaves its agents', async () => {
    await settings(page, 'Space')
    const row = page.locator('.pref-row').filter({ hasText: '/app' })
    await row.getByRole('button', { name: 'Remove', exact: true }).click()
    await expect(row).toHaveCount(0)
    expect(await projectsOf('octo')).toEqual(['site'])
    expect(await projectsOf('ayan')).toEqual([])
    expect(existsSync(join(polvo.home, 'app'))).toBe(true)
  })

  test('a project that only the file of an agent names shows as unavailable, and can be taken away', async () => {
    const file = join(polvo.dataDir, 'my-space', 'agents', 'ayan', 'agent.yaml')
    writeFileSync(file, readFileSync(file, 'utf8').replace(/^projects:.*$/m, 'projects: [gone]'))
    expect(await projectsOf('ayan')).toEqual(['gone'])
    await page.reload()
    await settings(page, 'Agents')
    await page.locator('.agent-picks').getByRole('button').filter({ hasText: 'Ayan' }).click()
    const projects = group(page, 'Projects')
    await expect(projects.locator('.pref-row')).toContainText('Unavailable in this space')
    await projects.getByRole('button', { name: 'Remove gone' }).click()
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(page.getByText('Saved', { exact: true })).toBeVisible()
    expect(await projectsOf('ayan')).toEqual([])
  })
})
