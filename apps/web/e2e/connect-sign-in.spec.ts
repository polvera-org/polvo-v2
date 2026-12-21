import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { expect, test } from '@playwright/test'
import { SIZES, shots, signIn, startPolvo, type Polvo } from './polvo'

test.use({ viewport: SIZES.desktop })

// The sandbox here is the fake of the server tests: a one-second install, then a login that prints its page.
const FAKE_SANDBOX = resolve('apps/server/tests/fixtures/fake_sandbox.sh')
const PAGE = 'https://claude.example/login'

test.describe('connecting Claude Code', () => {
  let polvo: Polvo

  test.beforeEach(() => {
    process.env.POLVO_SANDBOX_COMMAND = FAKE_SANDBOX
  })

  test.afterEach(async () => {
    delete process.env.POLVO_SANDBOX_COMMAND
    await polvo?.stop()
  })

  test('the main button follows each step to the sign-in link, and Save sends a pasted code', async ({ page, context }) => {
    polvo = await startPolvo(4211, 20)
    await context.route(`${PAGE}**`, (route) => route.fulfill({ contentType: 'text/html', body: '<h1>Sign in</h1>' }))
    await signIn(page, polvo)
    await page.getByRole('button', { name: 'Create space' }).click()
    await page.getByRole('button', { name: 'Continue' }).click()
    await page.locator('[data-provider="claude"]').click()
    const sheet = page.getByRole('dialog', { name: 'Set up Claude Code' })
    const save = sheet.getByRole('button', { name: 'Save' })
    await expect(save).toBeDisabled()
    await shots(page, 'connect-00-start')

    // A failed install says why, and Sign in starts again.
    writeFileSync(join(polvo.dataDir, 'fail-install'), '')
    await sheet.getByRole('button', { name: 'Sign in', exact: true }).click()
    await expect(sheet.getByRole('button', { name: 'Installing Claude Code…' })).toBeDisabled()
    await shots(page, 'connect-01-installing')
    await expect(sheet.getByRole('alert')).toContainText('could not resolve host', { timeout: 10_000 })
    await shots(page, 'connect-02-failed')

    rmSync(join(polvo.dataDir, 'fail-install'))
    await sheet.getByRole('button', { name: 'Sign in again' }).click()
    await expect(sheet.getByRole('button', { name: 'Getting the sign-in link…' })).toBeDisabled({ timeout: 10_000 })
    await shots(page, 'connect-03-starting')
    const link = sheet.getByRole('link', { name: 'Open sign-in link' })
    await expect(link).toHaveAttribute('href', PAGE, { timeout: 10_000 })
    await shots(page, 'connect-04-link')

    const popup = page.waitForEvent('popup')
    await link.click()
    await (await popup).waitForURL(PAGE)
    await page.bringToFront()
    await expect(sheet.getByRole('button', { name: 'Waiting for you to finish signing in…' })).toBeDisabled()
    await shots(page, 'connect-05-waiting')

    await sheet.getByRole('textbox', { name: 'Authorization code' }).fill('a-code')
    await expect(save).toBeEnabled()
    await save.click()
    await expect(sheet.getByRole('button', { name: 'Saving…' })).toBeDisabled()
    await shots(page, 'connect-06-saving')
    expect(running(polvo)).toHaveLength(1)
    // Cancel stops the sign-in on the server: its login program ends.
    await sheet.getByRole('button', { name: 'Cancel' }).click()
    await expect(sheet).toHaveCount(0)
    await expect.poll(() => running(polvo)).toEqual([])
  })

  test('the fee of a signed-in account changes without signing in again', async ({ page }) => {
    polvo = await startPolvo(4213, 20)
    await signIn(page, polvo)
    await page.getByRole('button', { name: 'Create space' }).click()
    await page.getByRole('button', { name: 'Continue' }).click()
    await page.locator('[data-provider="claude"]').click()
    let sheet = page.getByRole('dialog', { name: 'Set up Claude Code' })
    const fee = sheet.getByRole('textbox', { name: 'Monthly fee (USD, optional)' })
    await fee.fill('20')
    await sheet.getByRole('button', { name: 'Sign in', exact: true }).click()
    // The fee went with the sign-in, so it cannot change until the sign-in ends.
    await expect(fee).toBeDisabled()
    await shots(page, 'connect-07-fee-locked')
    await expect(sheet.getByRole('link', { name: 'Open sign-in link' })).toBeVisible({ timeout: 10_000 })
    const login = join(polvo.dataDir, 'oauth/claude')
    mkdirSync(login, { recursive: true })
    writeFileSync(join(login, '.credentials.json'), '{"claudeAiOauth":{"accessToken":"a-token"}}')
    await expect(sheet).toHaveCount(0, { timeout: 10_000 })

    await page.locator('[data-provider="claude"]').click()
    sheet = page.getByRole('dialog', { name: 'Manage Claude Code' })
    const save = sheet.getByRole('button', { name: 'Save' })
    await expect(save).toBeDisabled()
    await sheet.getByRole('textbox', { name: 'Monthly fee (USD, optional)' }).fill('200')
    await expect(save).toBeEnabled()
    await shots(page, 'connect-08-fee')
    await save.click()
    await expect(sheet).toHaveCount(0)

    await page.locator('[data-provider="claude"]').click()
    await expect(sheet.getByRole('textbox', { name: 'Monthly fee (USD, optional)' })).toHaveValue('200')
  })
})

/**
 * The programs that run for the sign-ins: the fake names a file after the pid of each.
 * A stopped program keeps its pid, in state Z, until the server collects it.
 */
function running(polvo: Polvo): string[] {
  const dir = join(polvo.dataDir, 'running')
  if (!existsSync(dir)) return []
  return readdirSync(dir).filter((name) => {
    const { stdout } = spawnSync('ps', ['-o', 'stat=', '-p', name.split('-').pop()!], { encoding: 'utf8' })
    return /^[^Z]/.test(stdout.trim())
  })
}
