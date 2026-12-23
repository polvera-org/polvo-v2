import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { PASSWORD, signIn, startPolvo, type Polvo } from './polvo'

let polvo: Polvo

test.beforeAll(async () => {
  polvo = await startPolvo(4218, 40)
})

test.afterAll(async () => {
  await polvo?.stop()
})

test('the space chosen last stays open when the answer for an earlier one comes late', async ({ page }) => {
  await signIn(page, polvo)
  const create = async (name: string) => {
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { root_path: join(polvo.dataDir, name), name },
    })
    return (await created.json()).id as string
  }
  const slow = await create('Slow')
  const last = await create('Last')
  await page.evaluate((id) => localStorage.setItem('pv2.live-space', JSON.stringify(id)), last)
  await page.reload()

  const current = (name: string) => page.getByRole('button', { name, exact: true })
  const choose = async (from: string, to: string) => {
    await current(from).click()
    await page.getByRole('menuitem', { name: to }).or(current(to)).first().click()
  }
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await expect(current('Last')).toBeVisible()

  let answer = () => {}
  const held = new Promise<void>((resolve) => (answer = resolve))
  await page.route(`**/api/v1/spaces/${slow}`, async (route) => {
    await held
    await route.continue()
  })
  await choose('Last', 'Slow')
  await expect(current('Slow')).toBeVisible()
  await choose('Slow', 'Last')
  await expect(current('Last')).toBeVisible()

  const answered = page.waitForResponse(`**/api/v1/spaces/${slow}`)
  answer()
  await (await answered).finished()
  // Time for the page to use the late answer, if it does.
  await page.waitForTimeout(300)
  await expect(current('Last')).toBeVisible()
  await expect(current('Slow')).toHaveCount(0)
})

test('signing out while the space is loading again leads to the sign-in page', async ({ page }) => {
  await page.goto(polvo.url)
  await page.getByLabel('Password', { exact: true }).fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign in' }).click()
  await page.getByRole('button', { name: 'Settings', exact: true }).click()

  let answer = () => {}
  const held = new Promise<void>((resolve) => (answer = resolve))
  const asked = page.waitForRequest((request) => /\/api\/v1\/spaces\/[^/]+$/.test(request.url()) && request.method() === 'GET')
  await page.route(/\/api\/v1\/spaces\/[^/]+$/, async (route) => {
    if (route.request().method() === 'GET') await held
    await route.continue()
  })
  await page.getByLabel('Space name').fill('Renamed')
  await page.getByLabel('Space name').press('Enter')
  await asked
  await page.getByRole('button', { name: 'Account', exact: true }).click()
  await page.getByRole('button', { name: 'Sign out', exact: true }).click()
  await expect(page.getByLabel('Password', { exact: true })).toBeVisible()
  answer()
  // Time for the page to use the late answer, if it does.
  await page.waitForTimeout(500)
  await expect(page.getByLabel('Password', { exact: true })).toBeVisible()
})

test('the space chosen while Polvo asks again stays open', async ({ page }) => {
  await page.goto(polvo.url)
  await page.getByLabel('Password', { exact: true }).fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign in' }).click()
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
  const [left, chosen] = spaces as { id: string; name: string }[]
  await page.evaluate((id) => localStorage.setItem('pv2.live-space', JSON.stringify(id)), left.id)
  await page.reload()
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await expect(page.getByLabel('Space name')).toHaveValue(left.name)

  let answer = () => {}
  const held = new Promise<void>((resolve) => (answer = resolve))
  const asked = page.waitForRequest('**/api/v1/health')
  await page.route('**/api/v1/health', async (route) => {
    await held
    await route.continue()
  })
  await page.getByLabel('Space name').fill('Left')
  await page.getByLabel('Space name').press('Enter')
  await asked
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  await button(left.name).click()
  await page.getByRole('menuitem', { name: chosen.name }).or(button(chosen.name)).first().click()
  await expect(button(chosen.name)).toBeVisible()

  const answered = page.waitForResponse('**/api/v1/health')
  answer()
  await (await answered).finished()
  // Time for the page to use the late answer, if it does.
  await page.waitForTimeout(500)
  await expect(button(chosen.name)).toBeVisible()
  await expect(button('Left')).toHaveCount(0)
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem('pv2.live-space')!))).toBe(chosen.id)
})

test('accounts that were refused before the sign-in do not open the app without them', async ({ page }) => {
  const answers: (() => void)[] = []
  await page.route('**/credentials/providers', async (route) => {
    const early = answers.length === 0
    await new Promise<void>((answer) => answers.push(answer))
    await (early ? route.fulfill({ status: 401, json: {} }) : route.continue())
  })
  await page.goto(polvo.url)
  await page.getByLabel('Password', { exact: true }).fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign in' }).click()
  await expect(page.getByRole('status')).toHaveText('Loading accounts…')
  await expect.poll(() => answers.length).toBe(2)
  answers[0]()
  // Time for the page to use the late answer, if it does.
  await page.waitForTimeout(300)
  await expect(page.getByRole('status')).toHaveText('Loading accounts…')
  answers[1]()
  await expect(page.getByRole('button', { name: 'Settings', exact: true })).toBeVisible()
})
