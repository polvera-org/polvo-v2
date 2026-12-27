import { spawn } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test } from '@playwright/test'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
let armDir: string

test.beforeAll(async () => {
  polvo = await startPolvo(4313, 40)
  armDir = mkdtempSync(join(tmpdir(), 'polvo-e2e-arm-'))
})
test.afterAll(async () => {
  await polvo?.stop()
  if (armDir) rmSync(armDir, { recursive: true, force: true })
})

test('a computer joins with a code, shows its state and is removed', async ({ page }) => {
  await signIn(page, polvo)
  await skipOnboarding(page)
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByRole('button', { name: 'Arms', exact: true }).click()
  await expect(page.getByText('No arms yet.')).toBeVisible()
  await shots(page, 'arms-empty')

  // Closing the panel gives the focus back to the button that opened it, and so does a code that was not made.
  const add = page.getByRole('button', { name: 'Add an arm' })
  await add.press('Enter')
  await page.getByRole('button', { name: 'Done' }).press('Enter')
  await expect(add).toBeFocused()
  await page.route('**/api/v1/arms/codes', (route) => route.abort())
  await add.press('Enter')
  await expect(page.getByText('No code was made.')).toBeVisible()
  await expect(add).toBeFocused()
  await page.unroute('**/api/v1/arms/codes')

  await add.click()
  const command = await page.locator('.arm-command code').innerText()
  expect(command).toContain(`polvo arm --hub ${polvo.url} --code `)
  await shots(page, 'arms-code')

  const [, , ...args] = command.split(' ')
  // An arm that stays connected never exits: it is stopped once it has joined.
  const joining = spawn(resolve(process.env.POLVO_BIN ?? 'target/debug/polvo'), [
    'arm',
    '--data-dir',
    armDir,
    '--name',
    'studio',
    ...args,
  ])
  try {
    let out = ''
    joining.stdout.on('data', (chunk: Buffer) => (out += chunk.toString()))
    await expect.poll(() => out).toContain('Joined.')
  } finally {
    joining.kill()
  }
  // The list is loaded again by coming back to it: the panel may already have closed by itself.
  await page.getByRole('button', { name: 'Appearance', exact: true }).click()
  await page.getByRole('button', { name: 'Arms', exact: true }).click()
  const row = page.getByRole('listitem').filter({ hasText: 'studio' })
  await expect(row).toContainText('Offline')

  // With an arm, the page shows how to clone the open space onto it.
  const clone = page.locator('section').filter({ has: page.getByRole('heading', { name: 'Clone this space' }) })
  const { spaces } = await page.evaluate(async () => (await fetch('/api/v1/spaces')).json())
  expect(spaces).toHaveLength(1)
  await expect(clone.locator('code').first()).toContainText(`'${polvo.url}/git/${spaces[0].id}' '`)
  await shots(page, 'arms-clone')

  await row.getByRole('button', { name: 'Remove studio' }).click()
  await shots(page, 'arms-remove')
  await page.getByRole('dialog').getByRole('button', { name: 'Remove', exact: true }).click()
  await expect(page.getByText('No arms yet.')).toBeVisible()

  // These two states need an arm that stays connected, and one of another version.
  const arm = (id: string, name: string, state: string, more?: object) => ({
    id,
    name,
    state,
    ...more,
    joined_at: '2026-12-26T09:30:00.000Z',
  })
  await page.route('**/api/v1/arms', (route) =>
    route.fulfill({
      json: {
        v: 1,
        arms: [
          arm('1', 'studio', 'online', { workbenches: 'ready' }),
          arm('3', 'mini', 'online', { workbenches: { missing: `<b>not bold</b> https://example.com/${'x'.repeat(400)}` } }),
          arm('2', 'a-computer-with-a-very-long-name-that-has-to-wrap-somewhere-on-a-phone-x', 'needs_update', {
            update: { arm_version: '0.2.1', hub_version: '0.2.2' },
          }),
        ],
      },
    }),
  )
  await page.getByRole('button', { name: 'Appearance', exact: true }).click()
  await page.getByRole('button', { name: 'Arms', exact: true }).click()
  await expect(page.getByText('Online', { exact: true })).toHaveCount(2)
  await expect(page.getByText('Ready for workbenches', { exact: true })).toBeVisible()
  const missing = page.getByText('<b>not bold</b>')
  await expect(missing).toBeVisible()
  // Another computer's words stay in their row.
  expect(await missing.evaluate((text) => text.scrollWidth - text.clientWidth)).toBeLessThanOrEqual(0)
  await expect(page.getByText('Needs an update', { exact: true })).toBeVisible()
  await expect(page.getByText('That computer runs Polvo 0.2.1 and the hub runs Polvo 0.2.2. Update the older one.')).toBeVisible()
  await shots(page, 'arms-states')
})
