import { spawn } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, type Page } from '@playwright/test'

export type Polvo = {
  url: string
  dataDir: string
  /** The server's home folder, where the folder picker starts and new spaces go. */
  home: string
  pairingCode: string
  stop: () => Promise<void>
}

/**
 * Starts a scripted Polvo server with its own data folder and home folder, so the first run
 * never writes to the real one. POLVO_BIN picks another binary.
 */
export async function startPolvo(port: number, delayMs: number, ...args: string[]): Promise<Polvo> {
  const url = `http://127.0.0.1:${port}`
  const dataDir = mkdtempSync(join(tmpdir(), 'polvo-e2e-'))
  // Outside the data folder: Polvo does not let agents work inside its own data.
  const home = mkdtempSync(join(tmpdir(), 'polvo-e2e-home-'))
  const proc = spawn(
    resolve(process.env.POLVO_BIN ?? 'target/debug/polvo'),
    ['serve', '--runtime', 'scripted', '--scripted-delay-ms', String(delayMs)].concat(
      ['--port', String(port), '--data-dir', dataDir],
      args,
    ),
    { stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, HOME: home } },
  )
  let stderr = ''
  proc.stderr.on('data', (chunk: Buffer) => (stderr += chunk.toString()))
  const exited = new Promise<void>((done) => proc.once('exit', () => done()))
  const stop = async () => {
    proc.kill('SIGTERM')
    await Promise.race([exited, new Promise((done) => setTimeout(done, 3_000))])
    rmSync(dataDir, { recursive: true, force: true })
    rmSync(home, { recursive: true, force: true })
  }

  const codeFile = join(dataDir, 'pairing-code')
  const deadline = Date.now() + 15_000
  while (Date.now() < deadline && proc.exitCode === null) {
    const healthy = await fetch(`${url}/api/v1/health`).then(
      (res) => res.status === 401,
      () => false,
    )
    const pairingCode = healthy && existsSync(codeFile) ? readFileSync(codeFile, 'utf8').trim() : ''
    if (pairingCode) return { url, dataDir, home, pairingCode, stop }
    await new Promise((done) => setTimeout(done, 100))
  }
  await stop()
  throw new Error(`Polvo did not start on port ${port}.\n${stderr}`)
}

export const PASSWORD = 'correct horse'

/** Opens the first-run link, which carries the pairing code, and sets `PASSWORD`. */
export async function signIn(page: Page, polvo: Polvo): Promise<void> {
  await page.goto(`${polvo.url}/#code=${polvo.pairingCode}`)
  const password = page.getByLabel('New password')
  await expect(password).toBeVisible({ timeout: 10_000 })
  await password.fill(PASSWORD)
  await page.getByLabel('Repeat the password').fill(PASSWORD)
  await page.getByRole('button', { name: 'Set password' }).click()
  await expect(password).toHaveCount(0, { timeout: 10_000 })
}

/** Takes the first run's defaults: a new space in ~/Polvo, the main agent as it is, no model, no project. */
export async function skipOnboarding(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'Create space' }).click()
  await page.getByRole('button', { name: 'Continue' }).click()
  await page.getByRole('button', { name: 'Skip for now' }).click()
  await page.getByRole('button', { name: 'Skip and finish' }).click()
}

/** Saves the layout, as Settings › Appearance does, and starts again. */
export async function setLayout(page: Page, layout: 'technical' | 'friendly'): Promise<void> {
  const { origin } = new URL(page.url())
  const saved = await page.request.put(`${origin}/api/v1/settings`, {
    headers: { Origin: origin },
    data: { layout },
  })
  expect(saved.ok()).toBe(true)
  await page.reload()
}

/** Turns on the friendly layout, and starts again on the chats. */
export async function useFriendly(page: Page): Promise<void> {
  await setLayout(page, 'friendly')
  await expect(page.getByRole('button', { name: 'Chats', exact: true })).toBeVisible({ timeout: 10_000 })
}

// POLVO_E2E_SHOTS=<folder> keeps a picture of every step in light and dark, at 800x600 and at a phone width.
const SHOT_DIR = process.env.POLVO_E2E_SHOTS
export const SIZES = { desktop: { width: 800, height: 600 }, phone: { width: 390, height: 844 } }

export async function shots(page: Page, name: string) {
  if (!SHOT_DIR) return
  mkdirSync(SHOT_DIR, { recursive: true })
  // Logos and the editor load late; the mouse stays off the cards.
  await page.waitForLoadState('networkidle')
  await page.mouse.move(0, 0)
  const size = page.viewportSize()!
  const before = await page.evaluate(() => document.documentElement.dataset.theme)
  for (const [label, viewport] of Object.entries(SIZES)) {
    await page.setViewportSize(viewport)
    for (const theme of ['light', 'dark'] as const) {
      await page.evaluate((value) => (document.documentElement.dataset.theme = value), theme)
      await page.screenshot({ path: join(SHOT_DIR, `${name}-${label}-${theme}.png`) })
    }
  }
  await page.evaluate((value) => (document.documentElement.dataset.theme = value), before)
  await page.setViewportSize(size)
}
