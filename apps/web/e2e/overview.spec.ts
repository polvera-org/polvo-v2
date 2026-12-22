import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { shots, signIn, startPolvo, type Polvo } from './polvo'

let polvo: Polvo

test.beforeAll(async () => {
  polvo = await startPolvo(4289, 40)
})

test.afterAll(async () => {
  await polvo?.stop()
})

test('the Overview shows no total while the accounts are unknown, and keeps them when a reload fails', async ({
  page,
}) => {
  const headers = { Origin: polvo.url }
  await signIn(page, polvo)
  const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
    headers,
    data: { root_path: join(polvo.home, 'studio'), name: 'Studio' },
  })
  expect(created.ok()).toBe(true)
  const { id } = await created.json()
  for (const [provider, monthly_fee_cents] of [
    ['opencode_go', 4000],
    ['openrouter', 500],
  ]) {
    const added = await page.request.post(`${polvo.url}/api/v1/credentials/providers`, {
      headers,
      data: { provider, alias: provider, secret: 'made-up', billing_space_id: id, monthly_fee_cents },
    })
    expect(added.ok()).toBe(true)
  }

  let failing = true
  let failures = 0
  await page.route('**/api/v1/credentials/providers', (route) => {
    if (!failing) return route.continue()
    failures++
    return route.fulfill({ status: 500, json: {} })
  })
  const usage = page.waitForResponse((res) => res.url().endsWith('/usage') && res.ok())
  await page.reload()
  await usage
  await page.getByRole('button', { name: 'Overview', exact: true }).click()
  const overview = page.locator('.overview')
  await expect(overview.getByRole('alert')).toContainText('The numbers did not load')
  await expect(overview).not.toContainText('$')
  await expect(overview).not.toContainText('None is billed')
  await shots(page, 'overview-accounts-failed')

  // The accounts load again when the window gets the focus back.
  failing = false
  await page.evaluate(() => window.dispatchEvent(new Event('focus')))
  await expect(overview).toContainText('Subscription fees $45.00')
  await expect(overview.locator('.overview-subscription')).toHaveText([/OpenCode Go\$40\.00/, /OpenRouter\$5\.00/])
  await shots(page, 'overview-fees')

  failing = true
  failures = 0
  await page.evaluate(() => window.dispatchEvent(new Event('focus')))
  await expect.poll(() => failures).toBeGreaterThan(0)
  await expect(overview).toContainText('Subscription fees $45.00')
})
