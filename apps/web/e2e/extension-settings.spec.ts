import { execFileSync } from 'node:child_process'
import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { PASSWORD, shots, signIn, SIZES, startPolvo, type Polvo } from './polvo'

const DEMO = `api: 0
title: Demo
credentials:
  - { key: token, label: Token, help: "It starts with demo-. The service shows it once, when you create it." }
  - { key: signing_secret, label: Signing secret }
settings:
  - { key: channel, label: Default channel, help: The channel that an action posts to when it names none. }
  - { key: name, label: Display name }
actions:
  post: { description: Post a message to a channel, run: [python3, actions/post.py] }
`
const TOKEN = 'demo-made-up-token'

let polvo: Polvo
let spaceId: string

/** Writes `extensions/<id>/extension.yaml` in the data folder. Polvo reads the folder at every request. */
function install(id: string, manifest: string) {
  const dir = join(polvo.dataDir, 'extensions', id)
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'extension.yaml'), manifest)
}

/** The demo extension as the API gives it. */
async function demo(page: Page) {
  const answer = await page.request.get(`${polvo.url}/api/v1/spaces/${spaceId}/extensions`)
  const { extensions } = (await answer.json()) as { extensions: { id: string; [key: string]: unknown }[] }
  return extensions.find((e) => e.id === 'demo')
}

async function openExtensions(page: Page) {
  await page.goto(polvo.url)
  const password = page.getByLabel('Password', { exact: true })
  const settings = page.getByRole('button', { name: 'Settings', exact: true })
  await expect(password.or(settings).first()).toBeVisible()
  if (await password.isVisible()) {
    await password.fill(PASSWORD)
    await page.getByRole('button', { name: 'Sign in' }).click()
  }
  await settings.click()
  await page.getByRole('button', { name: 'Extensions', exact: true }).click()
  // An extension that was open is open again.
  const back = page.getByRole('button', { name: 'All extensions' })
  await expect(back.or(page.getByText('An extension gives the agents')).first()).toBeVisible()
  if (await back.isVisible()) await back.click()
}

test.describe.configure({ mode: 'serial' })

test.beforeAll(async () => {
  polvo = await startPolvo(4301, 40)
})

test.afterAll(async () => {
  await polvo?.stop()
})

test('the section says what an extension is, and each installed one shows its state', async ({ page }) => {
  await signIn(page, polvo)
  const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
    headers: { Origin: polvo.url },
    data: { root_path: join(polvo.dataDir, 'my-space'), name: 'My space' },
  })
  expect(created.ok()).toBe(true)
  spaceId = ((await created.json()) as { id: string }).id
  await openExtensions(page)
  // Slack comes with Polvo. Its page has the manifest's own words, for agents and the owner alike.
  const row = (name: string) => page.getByRole('button', { name: new RegExp(`^${name}`) })
  const intro = page.getByText('An extension gives the agents and workflows of this space actions')
  await expect(row('Slack')).toContainText('slack.post')
  await expect(row('Slack')).toContainText('Not connected')
  // Polvo's schedules and tasks are no other service: they are the page Automations.
  await expect(page.locator('.extension-list').getByRole('button')).toHaveCount(1)
  await expect(intro).not.toContainText('None is installed.')
  await shots(page, 'extensions-new-space')
  // Slack describes its setup. Without a public address a space can post, with the bot token alone.
  await row('Slack').click()
  await expect(page.getByRole('heading', { name: 'What should Slack do here?' })).toBeVisible()
  await shots(page, 'extension-slack')
  await page.getByRole('button', { name: /^Only post/ }).click()
  await page.getByRole('button', { name: 'Continue' }).click()
  await page.getByLabel('Bot token').fill('xoxb-made-up-token')
  await page.keyboard.press('Tab')
  await page.getByRole('button', { name: 'Done', exact: true }).click()
  // Its page is content without the signing secret, and has the manifest's own words.
  await expect(page.locator('.extension-title')).toContainText('Connected')
  await expect(page.getByRole('alert')).toHaveCount(0)
  await expect(page.getByLabel('Signing secret')).toHaveAttribute('placeholder', '')
  await expect(page.getByText('Post text to a Slack channel')).not.toContainText('`')
  await expect(page.locator('.extension-page')).not.toContainText('**')
  await shots(page, 'extension-slack-posts-only')
  await page.getByRole('button', { name: 'Remove connection' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Remove connection' }).click()
  // Its page would be the setup from the start, so this goes to the list.
  await expect(row('Slack')).toContainText('Not connected')
  await expect(row('Slack')).toBeFocused()

  // Polvo starts without its own extensions when it cannot write them.
  rmSync(join(polvo.dataDir, 'extensions'), { recursive: true })
  await openExtensions(page)
  await expect(intro).toContainText('None is installed.')
  await shots(page, 'extensions-none')

  install('demo', DEMO)
  install('broken', 'api: 7\ntitle: Later\n')
  await openExtensions(page)
  await expect(row('Demo')).toContainText('demo.post')
  await expect(row('Demo')).toContainText('Not connected')
  await expect(row('broken')).toContainText('this Polvo reads only `api: 0`')
  await expect(row('broken')).toContainText('Cannot be read')
  await shots(page, 'extensions-list')

  // On a phone a long reason wraps, and the row stays inside the screen.
  await page.setViewportSize(SIZES.phone)
  for (const name of ['Demo', 'broken']) {
    const box = (await row(name).boundingBox())!
    expect(box.x).toBeGreaterThanOrEqual(0)
    expect(box.x + box.width).toBeLessThanOrEqual(SIZES.phone.width)
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(SIZES.phone.width)
  await page.setViewportSize(SIZES.desktop)

  // An extension that cannot be read has a page with the reason and nothing to fill in.
  await row('broken').click()
  await expect(page.getByRole('alert')).toContainText('this Polvo reads only `api: 0`')
  await expect(page.getByRole('button', { name: 'Connect' })).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Remove connection' })).toHaveCount(0)
  await shots(page, 'extension-broken')
  await page.getByRole('button', { name: 'All extensions' }).click()
  await expect(row('broken')).toBeFocused()
})

test('a space connects, changes one field, keeps what was typed, and removes the connection', async ({ page }) => {
  await openExtensions(page)
  const row = page.getByRole('button', { name: /^Demo/ })
  const field = (name: string) => page.getByLabel(name)
  const connect = page.getByRole('button', { name: 'Connect' })
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await row.click()
  await expect(page.getByRole('heading', { name: 'Demo' })).toBeVisible()
  await expect(page.getByText('It starts with demo-.')).toBeVisible()
  await expect(connect).toBeDisabled()
  await shots(page, 'extension-new')

  // What is typed stays while the owner is on another page, which leads back here, and the list says that it
  // is not saved.
  await field('Token').fill(TOKEN)
  await field('Default channel').fill('C1')
  await field('Display name').fill('Polvo')
  await expect(connect).toBeDisabled()
  await page.getByRole('button', { name: 'Space', exact: true }).click()
  await page.getByRole('button', { name: 'Extensions', exact: true }).click()
  await expect(field('Token')).toHaveValue(TOKEN)
  await page.getByRole('button', { name: 'All extensions' }).click()
  await expect(row).toContainText('Not saved')
  await row.click()
  await expect(field('Token')).toHaveValue(TOKEN)
  await expect(field('Token')).toHaveAttribute('type', 'password')
  // The browser does not fill the password of Polvo into it, nor offer to save it as one.
  await expect(field('Token')).toHaveAttribute('autocomplete', 'new-password')
  await expect(field('Default channel')).toHaveValue('C1')

  await field('Signing secret').fill('made-up-signing-secret')
  // On a small phone, with the button at the bottom edge and a field still focused. The pages' bar comes back
  // when the field is left, and must not do so before the click has landed.
  const size = page.viewportSize()!
  await page.setViewportSize({ width: 360, height: 800 })
  // By keyboard the bar is back before the button is scrolled into view, so it does not end up under it.
  await field('Token').focus()
  for (let i = 0; i < 4; i++) await page.keyboard.press('Tab')
  const bar = page.getByRole('navigation', { name: 'Pages' })
  await expect(connect).toBeFocused()
  await expect(bar).toBeVisible()
  const low = (await connect.boundingBox())!
  expect(low.y + low.height).toBeLessThanOrEqual((await bar.boundingBox())!.y)
  await field('Token').focus()
  await connect.evaluate((el) => el.scrollIntoView({ block: 'end' }))
  const at = (await connect.boundingBox())!
  expect(at.y + at.height).toBeGreaterThan(790)
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2)
  await expect(page.getByRole('status')).toHaveText('Connected.')
  await expect(bar).toBeVisible()
  await page.setViewportSize(size)
  await expect(page.locator('.extension-title')).toContainText('Connected')
  // A saved secret is never shown: the field is empty and says that one is saved.
  await expect(field('Token')).toHaveValue('')
  await expect(field('Token')).toHaveAttribute('placeholder', /^Saved\./)
  expect(await page.content()).not.toContain(TOKEN)
  await expect(save).toBeDisabled()
  await shots(page, 'extension-connected')

  // Saving one field sends that field only, so the others stay.
  await field('Default channel').fill('C2')
  await save.click()
  await expect(page.getByRole('status')).toHaveText('Saved.')
  expect(await demo(page)).toMatchObject({
    state: 'connected',
    credentials: [{ set: true }, { set: true }],
    settings: [{ value: 'C2' }, { value: 'Polvo' }],
  })

  // A slow save, and the owner leaves the page and opens it again before it ends: the page waits for it.
  const extensionUrl = `**/api/v1/spaces/*/extensions/demo`
  const all = page.getByRole('button', { name: 'All extensions' })
  let answer = () => {}
  await page.route(extensionUrl, async (route) => {
    await new Promise<void>((asked) => (answer = asked))
    await route.continue()
  })
  await field('Token').fill('demo-third-token')
  await field('Default channel').fill('C3')
  await save.click()
  await all.click()
  await row.click()
  await expect(field('Token')).toHaveValue('demo-third-token')
  await expect(save).toBeDisabled()
  await expect(page.getByRole('button', { name: 'Remove connection' })).toBeDisabled()
  await expect(field('Default channel')).toHaveAttribute('readonly')
  await shots(page, 'extension-reopened-while-saving')
  answer()
  // The secret that was saved leaves its field, and nothing is left to save.
  await expect(field('Token')).toHaveValue('')
  await expect(field('Default channel')).toHaveValue('C3')
  await expect(field('Default channel')).not.toHaveAttribute('readonly')
  await expect(save).toBeDisabled()
  await expect(page.getByRole('button', { name: 'Remove connection' })).toBeEnabled()
  // What is typed now is kept, as on any page.
  await field('Default channel').fill('C4')
  await all.click()
  await expect(row).toContainText('Not saved')
  await row.click()
  await expect(field('Default channel')).toHaveValue('C4')
  await field('Default channel').fill('C3')
  await all.click()
  await expect(row).toContainText('Connected')
  expect(await demo(page)).toMatchObject({ settings: [{ value: 'C3' }, { value: 'Polvo' }] })
  await page.unroute(extensionUrl)

  // A slow save that fails after the owner left: the row says why, and so does the page when it opens again.
  await page.route(extensionUrl, async (route) => {
    await new Promise<void>((asked) => (answer = asked))
    await route.abort()
  })
  await row.click()
  await field('Display name').fill('Squid')
  await save.click()
  await all.click()
  await expect(row).toContainText('Not saved')
  await expect(row).not.toContainText('Polvo cannot be reached.')
  answer()
  await expect(row).toContainText('Polvo cannot be reached.')
  await shots(page, 'extensions-save-failed-away')
  await row.click()
  await expect(page.getByRole('alert')).toHaveText('Polvo cannot be reached.')
  await expect(field('Display name')).toHaveValue('Squid')
  await page.unroute(extensionUrl)

  // A save that fails says so and keeps what was typed.
  await page.route(extensionUrl, (route) => route.abort())
  await field('Display name').fill('Octopus')
  await field('Token').fill('demo-second-token')
  await save.click()
  await expect(page.getByRole('alert')).toHaveText('Polvo cannot be reached.')
  await expect(field('Display name')).toHaveValue('Octopus')
  await expect(field('Token')).toHaveValue('demo-second-token')
  await shots(page, 'extension-save-failed')
  await page.unroute(extensionUrl)

  // An emptied setting is removed; the secret that was not typed again stays.
  await field('Token').fill('')
  await field('Display name').fill('')
  await save.click()
  await expect(page.getByRole('status')).toHaveText('Saved.')
  expect(await demo(page)).toMatchObject({
    credentials: [{ set: true }, { set: true }],
    settings: [{ value: 'C3' }, { value: '' }],
  })

  // Remove asks first.
  await page.getByRole('button', { name: 'Remove connection' }).click()
  const sheet = page.getByRole('dialog', { name: 'Remove the connection of Demo?' })
  await shots(page, 'extension-remove')
  await sheet.getByRole('button', { name: 'Cancel' }).click()
  expect(await demo(page)).toMatchObject({ state: 'connected' })
  await page.getByRole('button', { name: 'Remove connection' }).click()
  await sheet.getByRole('button', { name: 'Remove connection' }).click()
  await expect(sheet).toHaveCount(0)
  await expect(page.locator('.extension-title')).toContainText('Not connected')
  // The button that asked is gone with the connection: the focus is on the way back.
  await expect(page.getByRole('button', { name: 'All extensions' })).toBeFocused()
  await expect(field('Default channel')).toHaveValue('')
  expect(await demo(page)).toMatchObject({ state: 'not_connected', credentials: [{ set: false }, { set: false }] })
})

test('a connection says what is wrong with it, and one that cannot be used has only the reason and Remove', async ({ page }) => {
  await openExtensions(page)
  const connected = await page.request.put(`${polvo.url}/api/v1/spaces/${spaceId}/extensions/demo`, {
    headers: { Origin: polvo.url },
    data: { credentials: { token: TOKEN, signing_secret: 'made-up-signing-secret' } },
  })
  expect(connected.ok()).toBe(true)

  // A newer manifest asks for one more secret.
  install('demo', DEMO.replace('settings:', '  - { key: app_token, label: App token }\nsettings:'))
  await openExtensions(page)
  const row = page.getByRole('button', { name: /^Demo/i })
  await expect(row).toContainText('App token is needed')
  await expect(row).toContainText('Needs attention')
  await row.click()
  await expect(page.getByRole('alert')).toHaveText('App token is needed')
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await page.getByLabel('Default channel').fill('C3')
  await expect(save).toBeDisabled()
  await shots(page, 'extension-needs-secret')
  await page.getByLabel('App token').fill('made-up-app-token')
  await save.click()
  await expect(page.getByRole('status')).toHaveText('Saved.')
  await expect(page.getByRole('alert')).toHaveCount(0)

  // What was saved cannot be read: nothing can be saved over it, so the page has the reason and Remove only.
  const sql = `UPDATE extension_connections SET encrypted_credentials = 'v1:not-of-this-install'`
  execFileSync('sqlite3', [join(polvo.dataDir, 'polvo.sqlite3'), sql])
  await openExtensions(page)
  await expect(row).toContainText('Needs attention')
  await row.click()
  await expect(page.getByRole('alert')).toContainText('Remove the connection and connect again.')
  await expect(page.getByRole('heading', { name: 'Demo' })).toBeVisible()
  await expect(page.getByText('demo.post')).toBeVisible()
  await expect(page.getByRole('textbox')).toHaveCount(0)
  await expect(save).toHaveCount(0)
  await shots(page, 'extension-unreadable')
  await page.getByRole('button', { name: 'Remove connection' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Remove connection' }).click()
  await expect(page.locator('.extension-title')).toContainText('Not connected')
  await expect(page.getByRole('alert')).toHaveCount(0)
  await page.getByLabel('Token', { exact: true }).fill(TOKEN)
  await page.getByLabel('Signing secret').fill('made-up-signing-secret')
  await page.getByLabel('App token').fill('made-up-app-token')
  await page.getByRole('button', { name: 'Connect' }).click()
  await expect(page.getByRole('status')).toHaveText('Connected.')

  // The folder is gone: the connection is still listed, with nothing to fill in, until it is removed.
  rmSync(join(polvo.dataDir, 'extensions', 'demo'), { recursive: true })
  await openExtensions(page)
  await expect(row).toContainText('Needs attention')
  await shots(page, 'extensions-gone')
  await row.click()
  await expect(page.getByRole('alert')).not.toBeEmpty()
  await expect(save).toHaveCount(0)
  await shots(page, 'extension-gone')
  await page.getByRole('button', { name: 'Remove connection' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Remove connection' }).click()
  await expect(page.getByRole('button', { name: /^broken/ })).toBeVisible()
  await expect(row).toHaveCount(0)
  // Its row is gone, so the focus is at the top of the list.
  await expect(page.getByText('An extension gives the agents and workflows')).toBeFocused()
})
