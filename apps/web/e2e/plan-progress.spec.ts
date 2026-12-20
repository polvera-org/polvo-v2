import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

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

let polvo: Polvo
let spaceDir = ''
let projectDir = ''

test.describe.serial('Live plan progress', () => {
  test.use({ viewport: { width: 1440, height: 900 } })

  test.beforeAll(async () => {
    polvo = await startPolvo(4193, 250)
    spaceDir = join(polvo.dataDir, 'space')
    projectDir = mkdtempSync(join(tmpdir(), 'polvo-e2e-project-'))
    mkdirSync(join(projectDir, 'plans'), { recursive: true })
    writeFileSync(join(projectDir, 'plans/launch.plan'), PLAN_SOURCE)
  })

  test.afterAll(async () => {
    await polvo?.stop()
    rmSync(projectDir, { recursive: true, force: true })
  })

  test('signs in, opens a Git space, dispatches a .plan, and shows snapshot progress', async ({
    page,
  }) => {
    await signIn(page, polvo)

    const created = await page.evaluate(async ({ rootPath, projectPath }) => {
      const spaceRes = await fetch('/api/v1/spaces', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ root_path: rootPath, name: 'Plan Progress' }),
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

    await expect(planPane.locator('.plan-heading strong')).toHaveText('100%')

    // Plans and usage load after events only. When the last turn ended, the page asks for nothing.
    const asked: string[] = []
    page.on('request', (request) => asked.push(request.url()))
    await expect(async () => {
      asked.length = 0
      await page.waitForTimeout(4_500)
      expect(asked).toEqual([])
    }).toPass({ timeout: 20_000 })
  })
})
