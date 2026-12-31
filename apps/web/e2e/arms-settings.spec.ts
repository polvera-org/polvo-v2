import { spawn } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test } from '@playwright/test'
import { PASSWORD, shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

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
  let studioIs: [string, object?] = ['online', { workbenches: 'ready' }]
  await page.route('**/api/v1/arms', (route) =>
    route.fulfill({
      json: {
        v: 1,
        arms: [
          arm('1', 'studio', ...studioIs),
          arm('4', 'tower', 'online', { workbenches: 'ready' }),
          arm('3', 'mini', 'online', { workbenches: { missing: `<b>not bold</b> https://example.com/${'x'.repeat(400)}` } }),
          arm('2', 'a-computer-with-a-very-long-name-that-has-to-wrap-somewhere-on-a-phone-x', 'needs_update', {
            update: { arm_version: '0.2.1', hub_version: '0.2.2' },
          }),
        ],
      },
    }),
  )
  const workbench = (name: string, space: string, opened_by?: string) => ({
    id: `of ${space}`,
    name,
    space_id: space,
    space_name: space,
    opened_by,
    opened_at: '2026-12-26T09:30:00.000Z',
  })
  let workbenches = [workbench('build', 'Home', 'Ada'), workbench('build', 'Side project')]
  await page.route('**/api/v1/arms/1/workbenches', (route) => route.fulfill({ json: { v: 1, workbenches } }))
  // This one takes its time, and then fails.
  let answer = () => {}
  const slow = new Promise<void>((done) => (answer = done))
  await page.route('**/api/v1/arms/4/workbenches', async (route) => {
    await slow
    await route.fulfill({ status: 502, json: { v: 1, error: { code: 'arm_failed', message: 'The arm did not answer in time.', retry: 'safe' } } })
  })
  await page.getByRole('button', { name: 'Appearance', exact: true }).click()
  await page.getByRole('button', { name: 'Arms', exact: true }).click()
  await expect(page.getByText('Online', { exact: true })).toHaveCount(3)
  await expect(page.getByText('Ready for workbenches', { exact: true })).toHaveCount(2)
  const missing = page.getByText('<b>not bold</b>')
  await expect(missing).toBeVisible()
  // Another computer's words stay in their row.
  expect(await missing.evaluate((text) => text.scrollWidth - text.clientWidth)).toBeLessThanOrEqual(0)
  await expect(page.getByText('Needs an update', { exact: true })).toBeVisible()
  await expect(page.getByText('That computer runs Polvo 0.2.1 and the hub runs Polvo 0.2.2.')).toBeVisible()

  // The slow arm holds up nothing, and its error stays in its row.
  const studio = page.locator('#arm-1')
  const listed = studio.getByRole('list', { name: 'Workbenches' }).getByRole('listitem')
  await expect(listed).toHaveCount(2)
  await expect(listed.first()).toContainText('Home · Opened by Ada')
  answer()
  const tower = page.locator('#arm-4')
  await expect(tower).toContainText('The arm did not answer in time.')
  await shots(page, 'arms-states')
  await page.unroute('**/api/v1/arms/4/workbenches')
  await page.route('**/api/v1/arms/4/workbenches', (route) => route.fulfill({ json: { v: 1, workbenches: [] } }))
  await tower.getByRole('button', { name: 'Try again' }).press('Enter')
  await expect(tower).toContainText('No workbenches now.')
  await expect(tower).toBeFocused()
  await shots(page, 'arms-no-workbenches')

  // Removed by keyboard, and only the one of that space. A failure stays in the question.
  let removals = 0
  let fail = () => {}
  const failing = new Promise<void>((done) => (fail = done))
  await page.route('**/api/v1/arms/1/workbenches/Side%20project/build/of%20Side%20project', async (route) => {
    expect(route.request().method()).toBe('DELETE')
    const refuse = (status: number, code: string, message: string) =>
      route.fulfill({ status, json: { v: 1, error: { code, message, retry: 'safe' } } })
    removals++
    if (removals === 1) {
      await failing
      return refuse(502, 'arm_failed', 'The arm is asleep.')
    }
    if (removals === 2) return // No answer ever comes.
    if (removals === 3) return refuse(409, 'workbench_replaced', 'This workbench was gone already, and a new one has its name.')
    workbenches = workbenches.slice(0, 1)
    return route.fulfill({ status: 204 })
  })
  await studio.getByRole('button', { name: 'Remove workbench build of Side project' }).press('Enter')
  const question = page.getByRole('dialog', { name: 'Remove build?' })
  await expect(question).toContainText('Files that were not copied out of it are lost.')
  await shots(page, 'arms-remove-workbench')
  await question.getByRole('button', { name: 'Remove', exact: true }).press('Enter')

  // Nothing takes a running removal back, so nothing closes the question, and the focus stays.
  const running = question.getByRole('button', { name: 'Removing…' })
  await expect(running).toBeFocused()
  await expect(question.getByRole('button', { name: 'Cancel' })).toBeDisabled()
  await expect(question.getByRole('button', { name: 'Close' })).toBeDisabled()
  for (const key of ['Enter', 'Escape', 'Escape', 'Escape']) await page.keyboard.press(key)
  await expect(running).toBeFocused()
  await page.mouse.click(5, 5)
  await running.focus()
  await shots(page, 'arms-removing-workbench')
  // The arm goes offline: its list goes, the question stays and says how it ended.
  const armsChange = () =>
    page.evaluate(async () => {
      const post = async (path: string, body?: object) =>
        (
          await fetch(`/api/v1/arms/${path}`, {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: body && JSON.stringify(body),
          })
        ).json()
      const { code } = await post('codes')
      await post('join', { code, name: 'another' })
    })
  studioIs = ['offline']
  await armsChange()
  await expect(listed).toHaveCount(0)
  await expect(running).toBeVisible()
  fail()
  await expect(question.getByRole('alert')).toHaveText('The arm is asleep.')
  await expect(question.getByRole('button', { name: 'Remove', exact: true })).toBeFocused()
  expect(removals).toBe(1)
  await shots(page, 'arms-remove-workbench-failed')
  await page.keyboard.press('Escape')
  await expect(question).toHaveCount(0)
  await expect(studio).toBeFocused()

  studioIs = ['online', { workbenches: 'ready' }]
  await armsChange()
  await studio.getByRole('button', { name: 'Remove workbench build of Side project' }).press('Enter')
  const remove = question.getByRole('button', { name: 'Remove', exact: true })
  // Without an answer the question can be closed again after the time limit, which is short here.
  await page.evaluate(() => {
    const timeout = AbortSignal.timeout.bind(AbortSignal)
    AbortSignal.timeout = () => timeout(500)
  })
  await remove.press('Enter')
  await expect(question.getByRole('alert')).toContainText('Polvo does not know whether it was removed.')
  await expect(remove).toBeFocused()
  await expect(question.getByRole('button', { name: 'Cancel' })).toBeEnabled()
  await shots(page, 'arms-remove-workbench-no-answer')
  // The name is another workbench's by now: nothing was removed, and the question says so.
  await remove.press('Enter')
  await expect(question.getByRole('alert')).toHaveText('This workbench was gone already, and a new one has its name.')
  await shots(page, 'arms-remove-workbench-replaced')
  await page.keyboard.press('Escape')
  await expect(question).toHaveCount(0)
  await expect(listed).toHaveCount(2)

  await studio.getByRole('button', { name: 'Remove workbench build of Side project' }).press('Enter')
  await remove.press('Enter')
  await expect(question).toHaveCount(0)
  await expect(listed).toHaveCount(1)
  await expect(listed).toContainText('Home')
  await expect(studio).toBeFocused()
})

// The update needs an arm of another version: the list and the request are stubbed.
test('an arm that needs an update is updated from its row', async ({ page }) => {
  const arm = (id: string, name: string, update: object) => ({
    id,
    name,
    state: 'needs_update',
    joined_at: '2026-12-26T09:30:00.000Z',
    update: { arm_version: '0.2.8', hub_version: '0.2.9', ...update },
  })
  let studio: object = arm('1', 'studio', { state: 'ready' })
  await page.route('**/api/v1/arms', (route) =>
    route.fulfill({
      json: {
        v: 1,
        arms: [studio, arm('2', 'old-mini', { arm_version: '0.2.7' }), arm('3', 'ahead', { arm_version: '0.2.10' })],
      },
    }),
  )
  let asks = 0
  await page.route('**/api/v1/arms/1/update', (route) => {
    expect(route.request().method()).toBe('POST')
    if (++asks === 1) {
      const error = { code: 'not_asking', message: 'studio is not asking the hub now.', retry: 'safe' }
      return route.fulfill({ status: 409, json: { v: 1, error } })
    }
    studio = arm('1', 'studio', { state: 'asked' })
    return route.fulfill({ status: 202 })
  })

  // The test above set the password and made the space.
  await page.goto(polvo.url)
  await page.getByLabel('Password', { exact: true }).fill(PASSWORD)
  await page.getByLabel('Password', { exact: true }).press('Enter')
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByRole('button', { name: 'Arms', exact: true }).click()
  const row = page.locator('#arm-1')
  const update = row.getByRole('button', { name: 'Update studio' })
  await expect(update).toBeVisible()
  // One that cannot do it has the command and no button, and a newer one has neither.
  const old = page.locator('#arm-2')
  await expect(old.getByRole('button', { name: /^Update/ })).toHaveCount(0)
  await expect(old).toContainText('Its open workbenches end.')
  await expect(old.locator('.arm-command code')).toContainText('POLVO_VERSION=0.2.9')
  const ahead = page.locator('#arm-3')
  await expect(ahead).toContainText('Update the hub to Polvo 0.2.10')
  await expect(ahead.locator('code')).toHaveCount(0)
  await shots(page, 'arms-update-offered')
  await row.getByText('Update it by hand').press('Enter')
  await expect(row.locator('details')).toContainText('Its open workbenches end.')
  await expect(row.locator('.arm-command code')).toContainText('install.sh')
  await shots(page, 'arms-update-by-hand')
  await row.getByText('Update it by hand').press('Enter')

  // It asks first, and leaving the question keeps the focus.
  await update.press('Enter')
  const question = page.getByRole('dialog', { name: 'Update studio?' })
  await expect(question).toContainText('open workbenches, of every space, end and their files are lost')
  await shots(page, 'arms-update-question')
  await question.getByRole('button', { name: 'Cancel' }).press('Enter')
  await expect(update).toBeFocused()
  expect(asks).toBe(0)

  // A refusal stays in the question. Then the hub takes it.
  await update.press('Enter')
  const confirm = question.getByRole('button', { name: 'Update', exact: true })
  await confirm.press('Enter')
  await expect(question.getByRole('alert')).toHaveText('studio is not asking the hub now.')
  await confirm.press('Enter')
  const running = row.getByRole('button', { name: 'Updating studio' })
  await expect(running).toBeFocused()
  await expect(row.getByRole('status')).toContainText('on and awake')
  await shots(page, 'arms-update-asked')

  // Each state is said in its place: the row keeps its height, and the button its place and the focus.
  // Offsets, which the press of a button does not move.
  const place = () =>
    running.evaluate((button: HTMLElement) => {
      const li = button.closest('li')!
      return [button.offsetTop - li.offsetTop, li.offsetHeight]
    })
  const at = await place()
  const armsChange = () =>
    page.evaluate(async () => {
      const post = async (path: string, body?: object) =>
        (
          await fetch(`/api/v1/arms/${path}`, {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: body && JSON.stringify(body),
          })
        ).json()
      const { code } = await post('codes')
      await post('join', { code, name: 'another' })
    })
  const becomes = async (next: object) => {
    studio = next
    await armsChange()
  }
  await becomes(arm('1', 'studio', { state: 'waiting_for_package' }))
  await expect(row.getByRole('status')).toContainText('Waiting for the package')
  expect(await place()).toEqual(at)
  await shots(page, 'arms-update-waiting')
  await becomes({ ...arm('1', 'studio', { state: 'installing' }), state: 'offline' })
  await expect(row.getByRole('status')).toContainText('Installing.')
  await expect(running).toBeFocused()
  expect(await place()).toEqual(at)
  await shots(page, 'arms-update-installing')
  const why = `The new version got no answer from the hub. ${'x'.repeat(120)}`
  await becomes(arm('1', 'studio', { state: 'failed', message: why }))
  const again = row.getByRole('button', { name: 'Try again to update studio' })
  await expect(again).toBeFocused()
  await expect(row.getByRole('status')).toContainText(why)
  expect(await row.getByRole('status').evaluate((text) => text.scrollWidth - text.clientWidth)).toBeLessThanOrEqual(0)
  await shots(page, 'arms-update-failed')
  await again.press('Enter')
  await question.getByRole('button', { name: 'Update', exact: true }).press('Enter')
  await expect(running).toBeFocused()

  // Online again: nothing more to say, and the focus goes to the row.
  await becomes({ ...studio, state: 'online', update: undefined })
  await expect(row).toContainText('Online')
  await expect(row.getByRole('status')).toHaveCount(0)
  await expect(row).toBeFocused()

  // The same for the focus on the command by hand.
  await becomes(arm('1', 'studio', { state: 'ready' }))
  await row.getByText('Update it by hand').focus()
  await becomes({ ...studio, state: 'online', update: undefined })
  await expect(update).toHaveCount(0)
  await expect(row).toBeFocused()

  // Also when it comes back while the question is open.
  await becomes(arm('1', 'studio', { state: 'ready' }))
  await update.press('Enter')
  await becomes({ ...studio, state: 'online', update: undefined })
  await expect(update).toHaveCount(0)
  await question.getByRole('button', { name: 'Cancel' }).press('Enter')
  await expect(row).toBeFocused()
})
