import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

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
