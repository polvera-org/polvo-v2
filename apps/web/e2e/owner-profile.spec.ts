import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, startPolvo, type Polvo } from './polvo'

let polvo: Polvo

test.beforeAll(async () => {
  polvo = await startPolvo(4216, 0)
})

test.afterAll(async () => {
  await polvo?.stop()
})

async function openAccount(page: Page) {
  await page.reload()
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByRole('button', { name: 'Account', exact: true }).click()
}

test('the owner saves a name, and a failed load offers no save', async ({ page }) => {
  await signIn(page, polvo)
  const headers = { Origin: polvo.url }
  const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
    headers,
    data: { root_path: join(polvo.home, 'my-space'), name: 'My space' },
  })
  expect(created.ok()).toBe(true)
  // The language has no setting here, and a save of the name keeps it.
  const profile = `${polvo.url}/api/v1/profile`
  await page.request.put(profile, { headers, data: { name: '', language: 'pt-BR' } })

  await openAccount(page)
  const name = page.getByRole('textbox', { name: /^Name/ })
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await expect(name).toBeEditable()
  await expect(save).toBeDisabled()
  await expect(page.getByText('Your agents see this name.')).toBeVisible()

  await name.fill('  Maria ')
  await expect(save).toBeEnabled()
  await name.press('Enter')
  await expect(page.getByText('Saved.')).toBeVisible()
  await expect(name).toHaveValue('Maria')
  await expect(save).toBeDisabled()
  await shots(page, 'account-profile')

  await name.press('End')
  await name.pressSequentially('na')
  await expect(page.getByText('Saved.')).toHaveCount(0)
  await expect(save).toBeEnabled()

  await openAccount(page)
  await expect(name).toHaveValue('Maria')
  expect(await (await page.request.get(profile)).json()).toEqual({ v: 1, name: 'Maria', language: 'pt-BR' })

  await page.route('**/api/v1/profile', (route) => route.abort())
  await openAccount(page)
  await expect(page.getByRole('status')).toBeVisible()
  await expect(name).toBeDisabled()
  await expect(save).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Change password' })).toBeVisible()
  await shots(page, 'account-profile-not-loaded')
})
