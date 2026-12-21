import { spawn, type ChildProcess } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync, unlinkSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test } from '@playwright/test'

const ENABLED = process.env.POLVO_LIVE === '1'
const LIVE_PORT = 4198
const LIVE_ORIGIN = `http://127.0.0.1:${LIVE_PORT}`

test.describe.serial('Live SubQ + Docker vertical slice (POLVO_LIVE=1)', () => {
  test.skip(!ENABLED, 'Set POLVO_LIVE=1 (with SUBQ_API_KEY in env) to run live browser test')

  let tempRoot = ''
  let dataDir = ''
  let projectDir = ''
  let readonlyDir = ''
  let pairingCode = ''
  let serverProc: ChildProcess | null = null

  test.beforeAll(async () => {
    const binary = resolve(process.cwd(), 'target/release/polvo')
    if (!existsSync(binary)) {
      throw new Error(`Release binary not found at ${binary}; run cargo build --release -p polvo`)
    }

    tempRoot = mkdtempSync(join(tmpdir(), 'polvo-live-e2e-'))
    dataDir = join(tempRoot, 'data')
    projectDir = join(tempRoot, 'project')
    readonlyDir = join(tempRoot, 'fixture')
    const { mkdirSync } = await import('node:fs')
    mkdirSync(dataDir, { recursive: true })
    mkdirSync(projectDir, { recursive: true })
    mkdirSync(readonlyDir, { recursive: true })
    writeFileSync(join(readonlyDir, 'sentinel.txt'), 'SENTINEL-UI-LIVE\n')

    serverProc = spawn(
      binary,
      [
        'serve',
        '--port',
        String(LIVE_PORT),
        '--data-dir',
        dataDir,
        '--runtime',
        'live',
        '--dev-space',
        's1',
        '--project',
        projectDir,
        '--readonly',
        readonlyDir,
      ],
      {
        env: process.env,
        stdio: ['ignore', 'pipe', 'pipe'],
      },
    )

    const codePath = join(dataDir, 'pairing-code')
    const deadline = Date.now() + 20_000
    while (Date.now() < deadline) {
      if (existsSync(codePath)) {
        try {
          const res = await fetch(`${LIVE_ORIGIN}/api/v1/health`)
          if (res.status === 401 || res.status === 200) {
            pairingCode = readFileSync(codePath, 'utf8').trim()
            break
          }
        } catch {
          // keep waiting
        }
      }
      await new Promise((r) => setTimeout(r, 100))
    }
    if (!pairingCode) {
      throw new Error('Live server did not become ready with a pairing code')
    }
  })

  test.afterAll(async () => {
    if (serverProc && serverProc.exitCode === null) {
      serverProc.kill('SIGTERM')
      await new Promise<void>((r) => {
        serverProc?.once('exit', () => r())
        setTimeout(() => {
          serverProc?.kill('SIGKILL')
          r()
        }, 5000)
      })
    }
    if (tempRoot) {
      rmSync(tempRoot, { recursive: true, force: true })
    }
  })

  test('signs in, sends prompt to create note.md, reconnects after SSE abort, sees one answer and real host file', async ({
    page,
  }) => {
    test.setTimeout(120_000)
    const notePath = join(projectDir, 'note.md')
    if (existsSync(notePath)) unlinkSync(notePath)

    let abortedOnce = false
    await page.route(`**/api/v1/spaces/*/events*`, async (route) => {
      if (!abortedOnce) {
        abortedOnce = true
        await route.abort('failed')
        return
      }
      await route.continue()
    })

    // The first sign-in: the link carries the pairing code, so only a new password is asked
    await page.goto(`${LIVE_ORIGIN}/#code=${pairingCode}`)
    const password = page.getByLabel('New password')
    await expect(password).toBeVisible({ timeout: 10_000 })
    await password.fill('correct horse')
    await page.getByLabel('Repeat the password').fill('correct horse')
    await page.getByRole('button', { name: 'Set password' }).click()

    // Live chat composer appears
    const composer = page.locator('textarea').first()
    await expect(composer).toBeVisible({ timeout: 10_000 })
    await composer.fill(
      "Use the bash tool to write the exact text 'HELLO-LIVE-UI-99' to /workspace/project/note.md, then reply with DONE.",
    )
    await page.getByRole('button', { name: /send message/i }).click()

    // Wait for the real file on the host and exactly one assistant reply
    await expect.poll(() => existsSync(notePath), { timeout: 60_000 }).toBe(true)
    expect(readFileSync(notePath, 'utf8')).toContain('HELLO-LIVE-UI-99')

    const assistantMessages = page.locator('.pv-content-agent-message')
    await expect(assistantMessages).toHaveCount(1, { timeout: 60_000 })
    await expect(page.locator('.pv-content-thinking')).toHaveCount(0, { timeout: 60_000 })
    await expect(page.locator('.pv-tool').first()).toBeVisible()
    expect(abortedOnce).toBe(true)
  })
})
