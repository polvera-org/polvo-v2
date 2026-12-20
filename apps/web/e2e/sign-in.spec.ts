import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { PASSWORD, signIn, startPolvo, type Polvo } from './polvo'

let polvo: Polvo

test.beforeAll(async () => {
  polvo = await startPolvo(4206, 40)
})

test.afterAll(async () => {
  await polvo?.stop()
})

test('the first sign-in sets the password, and sign-out asks for it again', async ({ page }) => {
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
})
