import { spawn, type ChildProcess } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync, mkdirSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test } from '@playwright/test'

const PORT = 4197
const BASE_URL = `http://127.0.0.1:${PORT}`

let serverProc: ChildProcess | null = null
let dataDir = ''
let spaceDir = ''
let pairingCode = ''

async function startServer(): Promise<void> {
  dataDir = mkdtempSync(join(tmpdir(), 'polvo-p3-data-'))
  spaceDir = join(dataDir, 'my-git-space')
  const bin = resolve(process.cwd(), 'target/debug/polvo')

  serverProc = spawn(
    bin,
    ['serve', '--runtime', 'scripted', '--scripted-delay-ms', '40', '--port', String(PORT), '--data-dir', dataDir],
    { stdio: ['ignore', 'pipe', 'pipe'] },
  )

  pairingCode = await new Promise<string>((resolveCode, reject) => {
    let stdout = ''
    let stderr = ''
    const timer = setTimeout(() => reject(new Error(`Server start timeout.\nstdout:${stdout}\nstderr:${stderr}`)), 15_000)
    serverProc!.stdout?.on('data', (chunk: Buffer) => {
      stdout += chunk.toString()
      const m = stdout.match(/Pairing code[^:]*:\s*(\S+)/)
      if (m) {
        clearTimeout(timer)
        resolveCode(m[1])
      }
    })
    serverProc!.stderr?.on('data', (chunk: Buffer) => {
      stderr += chunk.toString()
    })
    serverProc!.on('exit', (code) => {
      clearTimeout(timer)
      reject(new Error(`Server exited early (${code}). stderr: ${stderr}`))
    })
  })
}

async function stopServer(): Promise<void> {
  if (serverProc) {
    serverProc.kill('SIGTERM')
    await new Promise((r) => setTimeout(r, 300))
    serverProc = null
  }
  if (dataDir) {
    rmSync(dataDir, { recursive: true, force: true })
  }
}

test.describe.serial('Phase 3 Workspace & Settings against live scripted Rust backend', () => {
  test.use({ viewport: { width: 1440, height: 900 } })

  test.beforeAll(async () => {
    await startServer()
  })

  test.afterAll(async () => {
    await stopServer()
  })

  test('pairs, creates a real Git space, verifies History, Wiki Search, Settings/Files agreement, and 3 destinations', async ({
    page,
  }) => {
    await page.goto(BASE_URL)

    // Pair browser via pairing form
    const codeInput = page.locator('input[placeholder*="pairing" i], input[aria-label*="pairing" i]').first()
    await expect(codeInput).toBeVisible({ timeout: 10_000 })
    await codeInput.fill(pairingCode)
    await page.getByRole('button', { name: /pair/i }).click()

    // Create a real Git space through the authenticated browser cookie session
    const created = await page.evaluate(
      async ({ rootPath }) => {
        const r = await fetch('/api/v1/spaces', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ root_path: rootPath, name: 'Phase3 Space' }),
        })
        return { status: r.status, body: await r.json() }
      },
      { rootPath: spaceDir },
    )
    expect(created.status).toBe(200)
    const spaceId = created.body.id as string

    // Create a wiki note linking to index.md and an external SOUL.md edit on disk
    mkdirSync(join(spaceDir, 'wiki'), { recursive: true })
    writeFileSync(
      join(spaceDir, 'wiki/decisions.md'),
      '# Decisions\n\n## Engine\n\nWe use Sandcrab. See [[index]] for home. PhraseMarker7731.\n',
    )
    writeFileSync(
      join(spaceDir, 'agents/polvo/SOUL.md'),
      '# Polvo\nEdited externally for Phase 3 gate.\n',
    )

    // Verify Settings (space detail) and Files API agree on external SOUL.md edit
    const agree = await page.evaluate(
      async ({ id }) => {
        const sp = await (await fetch(`/api/v1/spaces/${id}`)).json()
        const fl = await (await fetch(`/api/v1/spaces/${id}/file?root=agents&path=polvo/SOUL.md`)).json()
        // Trigger conflict save with stale revision
        const conflictResp = await fetch(`/api/v1/spaces/${id}/file`, {
          method: 'PUT',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            root: 'agents',
            path: 'polvo/SOUL.md',
            text: '# Unsaved User Draft\n',
            expected_revision: 'stale-rev-123',
          }),
        })
        return {
          soulFromSettings: sp.agents[0].soul,
          soulFromFile: fl.text,
          conflictStatus: conflictResp.status,
          conflictBody: await conflictResp.json(),
        }
      },
      { id: spaceId },
    )
    expect(agree.soulFromSettings).toContain('Edited externally for Phase 3 gate.')
    expect(agree.soulFromFile).toBe(agree.soulFromSettings)
    expect(agree.conflictStatus).toBe(409)
    expect(agree.conflictBody.error.code).toBe('revision_conflict')

    // Reload UI so LiveBackendProvider picks up the new Git space
    await page.reload()

    // Exactly 3 destinations in Main navigation
    const mainNav = page.getByRole('navigation', { name: 'Main' })
    await expect(mainNav.getByRole('button')).toHaveCount(3)

    // Open collapsed History panel in Files sidebar and see real Git commit
    const historyBtn = page.getByRole('button', { name: /History/i })
    await expect(historyBtn).toBeVisible()
    await historyBtn.click()
    await expect(page.getByTestId('live-history')).toContainText('Initial space bootstrap')

    // Wiki search box in Files sidebar finds PhraseMarker7731
    const wikiSearch = page.getByRole('searchbox', { name: 'Search wiki' })
    await expect(wikiSearch).toBeVisible()
    await wikiSearch.fill('PhraseMarker7731')
    await expect(page.getByTestId('wiki-search-box')).toContainText('Decisions')
  })
})
