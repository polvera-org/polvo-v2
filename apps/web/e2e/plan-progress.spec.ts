import { spawn, type ChildProcess } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test } from '@playwright/test'

const PORT = 4193
const BASE_URL = `http://127.0.0.1:${PORT}`
const PLAN_SOURCE = `# Launch checklist

## Executive summary
Define scope, then ship.

## Execution flow
\`\`\`polvo:flow
version: 1
steps:
  - { id: scope, phase: plan, agent: polvo, title: Define scope, depends_on: [] }
  - { id: ship, phase: build, agent: polvo, title: Ship it, depends_on: [scope] }
\`\`\`
`

let serverProc: ChildProcess | null = null
let dataDir = ''
let spaceDir = ''
let projectDir = ''
let pairingCode = ''

async function startServer(): Promise<void> {
  dataDir = mkdtempSync(join(tmpdir(), 'polvo-p6-data-'))
  spaceDir = join(dataDir, 'phase6-space')
  projectDir = join(dataDir, 'launch-project')
  mkdirSync(join(projectDir, 'plans'), { recursive: true })
  writeFileSync(join(projectDir, 'plans/launch.plan'), PLAN_SOURCE)
  const bin = resolve(process.cwd(), 'target/debug/polvo')
  serverProc = spawn(
    bin,
    [
      'serve',
      '--runtime',
      'scripted',
      '--scripted-delay-ms',
      '250',
      '--port',
      String(PORT),
      '--data-dir',
      dataDir,
    ],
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

test.describe.serial('Phase 6 live plan progress', () => {
  test.use({ viewport: { width: 1440, height: 900 } })

  test.beforeAll(async () => {
    await startServer()
  })

  test.afterAll(async () => {
    await stopServer()
  })

  test('pairs, opens a Git space, dispatches a .plan, and shows snapshot progress', async ({
    page,
  }) => {
    await page.goto(BASE_URL)
    const codeInput = page.locator('input[placeholder*="pairing" i], input[aria-label*="pairing" i]').first()
    await expect(codeInput).toBeVisible({ timeout: 10_000 })
    await codeInput.fill(pairingCode)
    await page.getByRole('button', { name: /pair/i }).click()
    await expect(codeInput).toHaveCount(0, { timeout: 10_000 })

    const created = await page.evaluate(async ({ rootPath, projectPath }) => {
      const spaceRes = await fetch('/api/v1/spaces', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ root_path: rootPath, name: 'Phase6 Space' }),
      })
      const space = await spaceRes.json()
      const attach = await fetch(`/api/v1/spaces/${space.id}/projects`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ local_path: projectPath, alias: 'Launch' }),
      })
      return {
        spaceStatus: spaceRes.status,
        attachStatus: attach.status,
        spaceId: space.id as string,
        threadId: space.threads[0].id as string,
      }
    }, { rootPath: spaceDir, projectPath: projectDir })
    expect(created.spaceStatus).toBe(200)
    expect(created.attachStatus).toBe(200)

    await page.reload()
    const chatPane = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(chatPane.getByText('Live', { exact: true })).toBeVisible({ timeout: 10_000 })

    const dispatched = await page.evaluate(
      async ({ spaceId, threadId }) => {
        const response = await fetch(`/api/v1/spaces/${spaceId}/plans/dispatch`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            operation_id: 'op_e2e_plan',
            parent_thread_id: threadId,
            source_path: 'projects/Launch/plans/launch.plan',
          }),
        })
        return { status: response.status, body: await response.json() }
      },
      { spaceId: created.spaceId, threadId: created.threadId },
    )
    expect(dispatched.status).toBe(200)

    const attachment = chatPane.locator('.plan-attachment')
    await expect(attachment).toBeVisible({ timeout: 10_000 })
    await expect(attachment.getByText('Launch checklist')).toBeVisible()
    await expect(attachment.getByRole('progressbar', { name: 'Plan completion' })).toBeVisible()
    await expect(attachment.getByText(/tasks · .* agents · \d+%/)).toBeVisible()

    await attachment.getByRole('button', { name: /View plan/ }).click()
    const planPane = page.getByRole('region', { name: 'launch.plan' })
    await expect(planPane.getByRole('progressbar', { name: 'Plan completion' })).toBeVisible({
      timeout: 10_000,
    })
    const scopeStep = planPane.getByRole('button', { name: /Define scope · Polvo · / })
    if (!(await scopeStep.isVisible())) {
      await planPane.getByRole('button', { name: /completed/ }).click()
    }
    await expect(scopeStep).toBeVisible()
    await expect(planPane.locator('.plan-heading strong')).toHaveText(/\d+%/)

    if (!(await scopeStep.isVisible())) {
      await planPane.getByRole('button', { name: /completed/ }).click()
    }
    await scopeStep.click()
    const task = page.getByRole('dialog', { name: 'Define scope' })
    const conversation = task.getByRole('button', { name: 'Open conversation' })
    await expect(conversation).toBeVisible()
    await conversation.click()
    await expect(page.getByText('Polvo · scope · Define scope')).toBeVisible({ timeout: 10_000 })
    await expect(page.getByRole('region', { name: 'Chat with Polvo' }).last()).toBeVisible()

    const listed = await page.evaluate(async (spaceId) => {
      const response = await fetch(
        `/api/v1/spaces/${spaceId}/plans?source_path=${encodeURIComponent('projects/Launch/plans/launch.plan')}`,
      )
      return response.json()
    }, created.spaceId)
    expect(listed.runs).toHaveLength(1)
  })
})
