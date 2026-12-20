import { existsSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { PASSWORD, startPolvo, type Polvo } from './polvo'

// POLVO_E2E_SHOTS=<folder> keeps a picture of every step in light and dark, at 800x600 and at a phone width.
const SHOT_DIR = process.env.POLVO_E2E_SHOTS
const SIZES = { desktop: { width: 800, height: 600 }, phone: { width: 390, height: 844 } }

async function shots(page: Page, name: string) {
  if (!SHOT_DIR) return
  mkdirSync(SHOT_DIR, { recursive: true })
  // Logos and the editor load late; the mouse stays off the cards.
  await page.waitForLoadState('networkidle')
  await page.mouse.move(0, 0)
  const size = page.viewportSize()!
  const before = await page.evaluate(() => document.documentElement.dataset.theme)
  for (const [label, viewport] of Object.entries(SIZES)) {
    await page.setViewportSize(viewport)
    for (const theme of ['light', 'dark'] as const) {
      await page.evaluate((value) => (document.documentElement.dataset.theme = value), theme)
      await page.screenshot({ path: join(SHOT_DIR, `${name}-${label}-${theme}.png`) })
    }
  }
  await page.evaluate((value) => (document.documentElement.dataset.theme = value), before)
  await page.setViewportSize(size)
}

test.use({ viewport: SIZES.desktop })

test.describe('first run', () => {
  let polvo: Polvo

  test.afterEach(async () => {
    await polvo?.stop()
  })

  test('from the link to a first reply with every default, then the app says what is missing', async ({ page }) => {
    polvo = await startPolvo(4208, 20)
    // Without the link, the screen asks for the code and says where to find it.
    await page.goto(polvo.url)
    await expect(page.getByRole('textbox', { name: 'Pairing code' })).toBeVisible()
    await expect(page.getByText('pairing-code', { exact: true })).toBeVisible()
    await shots(page, '01-code')

    // Until the owner picks a theme, the screens follow the system.
    await page.emulateMedia({ colorScheme: 'dark' })
    const background = () => page.locator('.welcome').evaluate((el) => getComputedStyle(el).backgroundColor)
    const system = await background()
    await page.evaluate(() => (document.documentElement.dataset.theme = 'dark'))
    expect(await background()).toBe(system)
    await page.evaluate(() => (document.documentElement.dataset.theme = 'system'))
    await page.emulateMedia({ colorScheme: 'light' })

    // The link fills the code, and the code leaves the address bar, also in the tab that shows the screen.
    await page.goto(`${polvo.url}/#code=${polvo.pairingCode}`)
    await expect(page.getByRole('heading', { name: 'Welcome to Polvo' })).toBeVisible()
    await expect(page.getByRole('textbox', { name: 'Pairing code' })).toHaveCount(0)
    expect(page.url()).toBe(`${polvo.url}/`)
    await shots(page, '02-password')
    await page.getByLabel('New password').fill(PASSWORD)
    await page.getByRole('button', { name: 'Set password' }).click()

    await expect(page.getByRole('heading', { name: 'Where should Polvo work?' })).toBeVisible()
    const folder = join(polvo.home, 'Polvo', 'My space')
    await expect(page.getByText(folder)).toBeVisible()
    await shots(page, '03-space')
    await page.getByRole('button', { name: 'Create space' }).click()

    await expect(page.getByRole('heading', { name: 'Meet your main agent' })).toBeVisible()
    await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Polvo')
    await shots(page, '04-agent')
    await page.getByRole('button', { name: 'Continue' }).click()

    await expect(page.getByRole('heading', { name: 'Connect a model' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Continue' })).toBeDisabled()
    await shots(page, '05-model')
    await page.getByRole('button', { name: 'Skip for now' }).click()

    await expect(page.getByRole('heading', { name: 'Bring a project' })).toBeVisible()
    await shots(page, '06-project')
    await page.getByRole('button', { name: 'Skip and finish' }).click()
    expect(existsSync(join(folder, 'space.yaml'))).toBe(true)

    // The empty chat offers a first message; the model picker, the composer and the context line say no model is connected.
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(chat.getByText('Live', { exact: true })).toBeVisible({ timeout: 10_000 })
    await expect(chat.getByRole('button', { name: 'No model connected' })).toBeVisible()
    await expect(chat.getByRole('button', { name: 'Connect a model' })).toBeVisible()
    await expect(chat.getByTestId('context-summary')).toContainText('Context for Polvo: no model')
    await shots(page, '07-empty-chat')
    const suggestion = chat.locator('.pv-suggestion')
    const prompt = (await suggestion.textContent())!.trim()
    await suggestion.click()
    await expect(chat.getByRole('textbox', { name: 'Message Polvo' })).toHaveValue(prompt)
    await chat.getByRole('button', { name: 'Send message' }).click()
    await expect(chat.getByText(`Acknowledged: ${prompt}. Scripted reply complete.`)).toBeVisible({ timeout: 10_000 })

    // The fix is one click away, and the first account connected there becomes the main agent's.
    await chat.getByRole('button', { name: 'Connect a model' }).click()
    await expect(page.getByTestId('credentials-panel')).toBeVisible()
    await page.locator('.provider-card[data-provider="openrouter"]').click()
    const sheet = page.getByRole('dialog', { name: 'Set up OpenRouter' })
    await sheet.getByLabel('API key').fill('made-up-key')
    await sheet.getByRole('button', { name: 'Connect' }).click()
    const spaces = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    await expect
      .poll(async () => (await (await page.request.get(`${polvo.url}/api/v1/spaces/${spaces.spaces[0].id}`)).json()).default_model)
      .toBe('openrouter/auto')
    await page.getByRole('button', { name: 'Workspace', exact: true }).click()
    await expect(chat.getByRole('button', { name: 'No model connected' })).toHaveCount(0)

    // A reload keeps the app: the first run is over once a space exists.
    await page.reload()
    await expect(page.getByRole('heading', { name: 'Where should Polvo work?' })).toHaveCount(0)
    await expect(page.getByRole('region', { name: 'Chat with Polvo' })).toBeVisible({ timeout: 10_000 })
  })

  test('through every step: a chosen folder, a renamed agent, a model and a project', async ({ page }) => {
    polvo = await startPolvo(4209, 20)
    mkdirSync(join(polvo.home, 'Work'))
    mkdirSync(join(polvo.home, 'code', 'app'), { recursive: true })
    mkdirSync(join(polvo.home, '.hidden'))

    await page.goto(`${polvo.url}/#code=${polvo.pairingCode}`)
    await page.getByLabel('New password').fill(PASSWORD)
    await page.getByRole('button', { name: 'Set password' }).click()

    // The two cards line up, and the chosen one keeps its look under the mouse, in both themes.
    const tops = await page.locator('.choice small').evaluateAll((els) => els.map((el) => el.getBoundingClientRect().top))
    expect(tops[0]).toBe(tops[1])
    const chosen = page.getByRole('button', { name: /New space/ })
    for (const theme of ['light', 'dark']) {
      await page.evaluate((value) => (document.documentElement.dataset.theme = value), theme)
      await page.mouse.move(0, 0)
      const still = await chosen.evaluate((el) => getComputedStyle(el).backgroundColor)
      await chosen.hover()
      expect(await chosen.evaluate((el) => getComputedStyle(el).backgroundColor)).toBe(still)
    }
    await page.evaluate(() => (document.documentElement.dataset.theme = 'light'))

    // Space: a name and a location picked in the folder browser.
    await page.getByLabel('Space name').fill('Studio')
    await page.getByRole('button', { name: 'Choose location' }).click()
    // ~/Polvo does not exist yet, so the browser starts at its parent, the home folder, and says so.
    const browser = page.getByRole('group', { name: 'Browse for location' })
    await expect(browser.getByText('does not exist yet')).toBeVisible()
    await expect(browser.getByRole('button', { name: 'Work' })).toBeVisible()
    await expect(browser.getByRole('button', { name: '.hidden' })).toHaveCount(0)
    await shots(page, '08-folder-picker')
    await browser.getByRole('button', { name: 'Work' }).click()
    await browser.getByRole('button', { name: 'Use this folder' }).click()
    const folder = join(polvo.home, 'Work', 'Studio')
    await expect(page.getByText(folder)).toBeVisible()
    await page.getByRole('button', { name: 'Create space' }).click()

    // Main agent: a new name.
    await page.getByLabel('Name', { exact: true }).fill('Octo')
    await page.getByRole('button', { name: 'Continue' }).click()

    // Model: an OpenRouter key; the scripted runtime passes the check.
    await expect(page.getByRole('heading', { name: 'Connect a model' })).toBeVisible()
    await page.locator('.provider-card[data-provider="openrouter"]').click()
    const sheet = page.getByRole('dialog', { name: 'Set up OpenRouter' })
    await sheet.getByLabel('API key').fill('made-up-key')
    await sheet.getByRole('button', { name: 'Connect' }).click()
    // The check and Continue show without scrolling, at 800x600.
    await expect(page.getByRole('status').filter({ hasText: 'openrouter answers' })).toBeInViewport()
    await expect(page.getByRole('button', { name: 'Continue' })).toBeInViewport()
    await shots(page, '09-model-checked')
    await page.getByRole('button', { name: 'Continue' }).click()

    // A project, which the main agent gets.
    await expect(page.getByRole('heading', { name: 'Bring a project' })).toBeVisible()
    await page.getByRole('button', { name: 'Choose project folder' }).click()
    const projects = page.getByRole('group', { name: 'Browse for project folder' })
    await projects.getByRole('button', { name: 'code' }).click()
    await projects.getByRole('button', { name: 'app' }).click()
    await projects.getByRole('button', { name: 'Use this folder' }).click()
    await page.getByRole('button', { name: 'Attach project' }).click()
    await expect(page.getByRole('listitem').filter({ hasText: 'app' })).toBeVisible()
    await shots(page, '10-project-done')
    await page.getByRole('button', { name: 'Finish' }).click()

    // The app: the renamed agent, a model in the picker, and a first message about the project.
    const chat = page.getByRole('region', { name: 'Chat with Octo' })
    await expect(chat.getByText('Live', { exact: true })).toBeVisible({ timeout: 10_000 })
    await expect(chat.getByRole('button', { name: 'No model connected' })).toHaveCount(0)
    await expect(chat.getByTestId('context-summary')).toContainText('projects app')
    await expect(chat.locator('.pv-suggestion')).toContainText('Read the app project')
    await shots(page, '11-app')

    const spaces = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    const detail = await (await page.request.get(`${polvo.url}/api/v1/spaces/${spaces.spaces[0].id}`)).json()
    expect(detail.default_model).toBe('openrouter/auto')
    expect(detail.agents[0].name).toBe('Octo')
    expect(detail.agents[0].projects).toEqual(['app'])

    // Add space shows the same form.
    await page.getByTitle('Switch space').click()
    await page.getByRole('button', { name: 'Add space' }).click()
    await page.getByRole('button', { name: 'Existing folder' }).click()
    await expect(page.getByRole('button', { name: 'Choose space folder' })).toBeVisible()
    await expect(page.getByText('If the folder is not a space yet')).toBeVisible()
    await shots(page, '12-add-space')
  })
})
