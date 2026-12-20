import { spawn, execFileSync, type ChildProcess } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test } from '@playwright/test'

const PORT = 4195
const BASE_URL = `http://127.0.0.1:${PORT}`

let serverProc: ChildProcess | null = null
let dataDir = ''
let spaceDir = ''
let pairingCode = ''

async function startServer(): Promise<void> {
  dataDir = mkdtempSync(join(tmpdir(), 'polvo-p5-data-'))
  spaceDir = join(dataDir, 'phase5-space')
  const bin = resolve(process.cwd(), 'target/debug/polvo')
  serverProc = spawn(
    bin,
    ['serve', '--runtime', 'scripted', '--scripted-delay-ms', '40', '--port', String(PORT), '--data-dir', dataDir],
    { stdio: ['ignore', 'pipe', 'pipe'] },
  )
  pairingCode = await new Promise<string>((resolveCode, reject) => {
    let stdout = ''
    let stderr = ''
    const timer = setTimeout(() => reject(new Error(`Server start timeout.\n${stderr}`)), 15_000)
    serverProc!.stdout?.on('data', (chunk: Buffer) => {
      stdout += chunk.toString()
      const match = stdout.match(/Pairing code[^:]*:\s*(\S+)/)
      if (match) {
        clearTimeout(timer)
        resolveCode(match[1])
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
  if (dataDir) rmSync(dataDir, { recursive: true, force: true })
}

function sqlQuote(value: string): string {
  return `'${value.replace(/'/g, "''")}'`
}

function seedProposal(opts: {
  id: string
  spaceId: string
  threadId: string
  reason: string
  proposed: string
  revision: string
}): void {
  const now = new Date().toISOString()
  const db = join(dataDir, 'polvo.sqlite3')
  const diff = `--- a/agents/polvo/SOUL.md\n+++ b/agents/polvo/SOUL.md\n@@\n+${opts.proposed.trim()}\n`
  const sql = `
    INSERT INTO proposals
      (id, space_id, agent_id, thread_id, run_id, group_id, state, reason,
       steer_feedback, requested_access_json, content_hash, created_at, updated_at, resolved_at)
    VALUES (
      ${sqlQuote(opts.id)}, ${sqlQuote(opts.spaceId)}, 'polvo', ${sqlQuote(opts.threadId)},
      NULL, 'grp_e2e', 'pending', ${sqlQuote(opts.reason)}, NULL, '[]',
      ${sqlQuote(opts.id)}, ${sqlQuote(now)}, ${sqlQuote(now)}, NULL
    );
    INSERT INTO proposal_files (proposal_id, path, base_revision, proposed_bytes, diff_text)
    VALUES (
      ${sqlQuote(opts.id)}, 'agents/polvo/SOUL.md', ${sqlQuote(opts.revision)},
      CAST(${sqlQuote(opts.proposed)} AS BLOB), ${sqlQuote(diff)}
    );
  `
  execFileSync('sqlite3', [db, sql], { encoding: 'utf8' })
}

test.describe.serial('Phase 5 inline identity proposals', () => {
  test.use({ viewport: { width: 1440, height: 900 } })

  test.beforeAll(async () => {
    await startServer()
  })

  test.afterAll(async () => {
    await stopServer()
  })

  test('shows a pending card in chat, marks the thread, and applies without starting a run', async ({
    page,
  }) => {
    await page.goto(BASE_URL)
    const codeInput = page.locator('input[placeholder*="pairing" i], input[aria-label*="pairing" i]').first()
    await expect(codeInput).toBeVisible({ timeout: 10_000 })
    await codeInput.fill(pairingCode)
    await page.getByRole('button', { name: /pair/i }).click()

    const created = await page.evaluate(async ({ rootPath }) => {
      const response = await fetch('/api/v1/spaces', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ root_path: rootPath, name: 'Phase5 Space' }),
      })
      return { status: response.status, body: await response.json() }
    }, { rootPath: spaceDir })
    expect(created.status).toBe(200)
    const spaceId = created.body.id as string
    const threadId = created.body.threads[0].id as string
    const soul = readFileSync(join(spaceDir, 'agents/polvo/SOUL.md'))
    const revision = createHash('sha256').update(soul).digest('hex')
    const proposed = '# Polvo\nApplied from the proposal card.\n'
    seedProposal({
      id: 'prop_e2e_apply',
      spaceId,
      threadId,
      reason: 'Clarify standing instructions',
      proposed,
      revision,
    })

    await page.reload()
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(chatPane.getByText('Live', { exact: true })).toBeVisible({ timeout: 10_000 })
    const card = chatPane.locator('.pv-proposal-card[data-state="pending"]')
    await expect(card).toBeVisible()
    await expect(card.getByText('Clarify standing instructions')).toBeVisible()
    await expect(page.locator('aside.roster').getByLabel('Pending identity proposal')).toBeVisible()
    await expect(chatPane.getByRole('textbox', { name: 'Message Polvo' })).toBeEnabled()

    await card.locator('summary', { hasText: 'agents/polvo/SOUL.md' }).click()
    await expect(card.locator('pre')).toContainText('Applied from the proposal card.')
    await card.getByRole('button', { name: 'Apply' }).click()
    await expect(chatPane.getByText('Identity changes take effect on next launch.')).toBeVisible()
    await expect(chatPane.getByRole('button', { name: 'Send message' })).toBeVisible()

    const soulAfter = await page.evaluate(async (id) => {
      const file = await (await fetch(`/api/v1/spaces/${id}/file?root=agents&path=polvo/SOUL.md`)).json()
      return file.text as string
    }, spaceId)
    expect(soulAfter).toBe(proposed)
  })
})
