import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { shots, signIn, startPolvo, type Polvo } from './polvo'

let polvo: Polvo

test.beforeAll(async () => {
  polvo = await startPolvo(4215, 40)
})

test.afterAll(async () => {
  await polvo?.stop()
})

test("an API account offers its provider's defaults, and the models its owner picks reach the agent model picker", async ({
  page,
}) => {
  const headers = { Origin: polvo.url }
  await signIn(page, polvo)
  const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
    headers,
    data: { root_path: join(polvo.dataDir, 'my-space'), name: 'My space' },
  })
  expect(created.ok()).toBe(true)
  const added = await page.request.post(`${polvo.url}/api/v1/credentials/providers`, {
    headers,
    data: { provider: 'opencode_go', alias: 'go', secret: 'made-up' },
  })
  expect(added.ok()).toBe(true)
  // The provider's own list, which the server would read with the key.
  await page.route('**/available-models', (route) =>
    route.fulfill({
      json: {
        v: 1,
        models: [
          { id: 'glm-5.4', name: 'GLM 5.4' },
          { id: 'kimi-k4', name: 'Kimi K4' },
        ],
      },
    }),
  )
  await page.reload()

  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByRole('button', { name: 'Credentials', exact: true }).click()
  await page.getByRole('button', { name: /OpenCode Go/ }).click()
  const dialog = page.getByRole('dialog')
  const models = dialog.getByRole('list', { name: 'Models' })
  await expect(models.getByRole('listitem')).toHaveText([
    /glm-5\.4/,
    /kimi-k3\.1-pro/,
    /minimax-m4/,
    /deepseek-v4\.1-flash/,
    /qwen4-max/,
    /subq-savant-1\.4-free/,
  ])
  await shots(page, 'provider-models')

  await dialog.getByRole('button', { name: 'Remove minimax-m4' }).click()
  const add = dialog.getByRole('button', { name: 'Add a model' })
  await add.click()
  // A listed model the account already offers is not offered twice.
  await expect(page.getByRole('option', { name: /GLM 5\.4/ })).toHaveCount(0)
  await page.getByRole('option', { name: /Kimi K4/ }).click()
  await add.click()
  await page.getByRole('combobox', { name: 'Search add a model' }).fill('my-own-model')
  await shots(page, 'provider-models-add')
  await page.getByRole('option', { name: 'Add “my-own-model”' }).click()
  await expect(models.getByRole('listitem')).toHaveCount(7)
  await dialog.getByRole('button', { name: 'Save changes' }).click()
  await expect(dialog).toHaveCount(0)

  await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: 'Workspace', exact: true }).click()
  await page.getByRole('button', { name: 'Manage agents' }).click()
  await page.getByRole('button', { name: 'Default model' }).click()
  await expect(page.getByRole('option', { name: /my-own-model/ })).toHaveCount(1)
  await expect(page.getByRole('option', { name: /kimi-k4/ })).toHaveCount(1)
  await expect(page.getByRole('option', { name: /minimax-m4/ })).toHaveCount(0)
})
