import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, request, test } from '@playwright/test'
import { PASSWORD, signIn, startPolvo, type Polvo } from './polvo'

let polvo: Polvo

test.beforeAll(async () => {
  polvo = await startPolvo(4206, 40)
})

test.afterAll(async () => {
  await polvo?.stop()
})

test('the first sign-in sets the password, and sign-out here or elsewhere asks for it again', async ({ page }) => {
  await signIn(page, polvo)
  const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
    headers: { Origin: polvo.url },
    data: { root_path: join(polvo.dataDir, 'my-space'), name: 'My space' },
  })
  expect(created.ok()).toBe(true)
  // The session outlives the page.
  await page.reload()

  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByRole('button', { name: 'Account', exact: true }).click()
  await page.getByRole('button', { name: 'Sign out' }).click()

  const password = page.getByLabel('Password', { exact: true })
  await expect(password).toBeVisible()
  await expect(page.getByRole('textbox', { name: 'Pairing code' })).toHaveCount(0)

  await password.fill('wrong password')
  await page.getByRole('button', { name: 'Sign in' }).click()
  await expect(page.getByRole('alert')).toContainText('Wrong password')

  // The wait after one wrong try is a quarter second.
  await page.waitForTimeout(300)
  await password.fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign in' }).click()
  await expect(password).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Settings', exact: true })).toBeVisible()

  // A password change in another browser ends this session; the next event shows the sign-in screen.
  const other = await request.newContext({ baseURL: polvo.url, extraHTTPHeaders: { Origin: polvo.url } })
  expect((await other.post('/api/v1/auth/sign-in', { data: { password: PASSWORD } })).status()).toBe(204)
  const change = { current_password: PASSWORD, new_password: PASSWORD }
  expect((await other.post('/api/v1/auth/password', { data: change })).status()).toBe(204)
  await other.dispose()
  writeFileSync(join(polvo.dataDir, 'my-space', 'note.md'), 'hello')
  await expect(password).toBeVisible()
})
