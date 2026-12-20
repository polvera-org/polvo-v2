import { spawn } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, type Page } from '@playwright/test'

export type Polvo = {
  url: string
  dataDir: string
  pairingCode: string
  stop: () => Promise<void>
}

/** Starts a scripted Polvo server with its own data folder. POLVO_BIN picks another binary. */
export async function startPolvo(port: number, delayMs: number, ...args: string[]): Promise<Polvo> {
  const url = `http://127.0.0.1:${port}`
  const dataDir = mkdtempSync(join(tmpdir(), 'polvo-e2e-'))
  const proc = spawn(
    resolve(process.env.POLVO_BIN ?? 'target/debug/polvo'),
    ['serve', '--runtime', 'scripted', '--scripted-delay-ms', String(delayMs)].concat(
      ['--port', String(port), '--data-dir', dataDir],
      args,
    ),
    { stdio: ['ignore', 'ignore', 'pipe'] },
  )
  let stderr = ''
  proc.stderr.on('data', (chunk: Buffer) => (stderr += chunk.toString()))
  const exited = new Promise<void>((done) => proc.once('exit', () => done()))
  const stop = async () => {
    proc.kill('SIGTERM')
    await Promise.race([exited, new Promise((done) => setTimeout(done, 3_000))])
    rmSync(dataDir, { recursive: true, force: true })
  }

  const codeFile = join(dataDir, 'pairing-code')
  const deadline = Date.now() + 15_000
  while (Date.now() < deadline && proc.exitCode === null) {
    const healthy = await fetch(`${url}/api/v1/health`).then(
      (res) => res.status === 401,
      () => false,
    )
    const pairingCode = healthy && existsSync(codeFile) ? readFileSync(codeFile, 'utf8').trim() : ''
    if (pairingCode) return { url, dataDir, pairingCode, stop }
    await new Promise((done) => setTimeout(done, 100))
  }
  await stop()
  throw new Error(`Polvo did not start on port ${port}.\n${stderr}`)
}

export const PASSWORD = 'correct horse'

/** Opens the app and signs in for the first time, with the pairing code and `PASSWORD`. */
export async function signIn(page: Page, polvo: Polvo): Promise<void> {
  await page.goto(polvo.url)
  const code = page.getByRole('textbox', { name: 'Pairing code' })
  await expect(code).toBeVisible({ timeout: 10_000 })
  await code.fill(polvo.pairingCode)
  await page.getByLabel('New password').fill(PASSWORD)
  await page.getByRole('button', { name: 'Set password and sign in' }).click()
  await expect(code).toHaveCount(0, { timeout: 10_000 })
}
