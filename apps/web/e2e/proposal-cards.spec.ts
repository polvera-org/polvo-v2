import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
let spaceDir = ''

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
  const db = join(polvo.dataDir, 'polvo.sqlite3')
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

test.describe.serial('Identity proposal cards', () => {
  test.use({ viewport: { width: 1440, height: 900 } })

  test.beforeAll(async () => {
    polvo = await startPolvo(4195, 40)
    spaceDir = join(polvo.dataDir, 'space')
  })

  test.afterAll(async () => {
    await polvo?.stop()
  })

  test('shows a pending card in chat, marks the thread, and applies without starting a run', async ({
    page,
  }) => {
    await signIn(page, polvo)

    const created = await page.evaluate(async ({ rootPath }) => {
      const response = await fetch('/api/v1/spaces', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ root_path: rootPath, name: 'Proposal Cards' }),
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
    await expect(chatPane).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
    const card = chatPane.locator('.pv-proposal-card[data-state="pending"]')
    await expect(card).toBeVisible()
    await expect(card.getByText('Clarify standing instructions')).toBeVisible()
    await expect(page.locator('aside.roster').getByLabel('Pending identity proposal')).toBeVisible()
    await expect(chatPane.getByRole('textbox', { name: 'Message Polvo' })).toBeEnabled()

    await card.locator('summary', { hasText: 'agents/polvo/SOUL.md' }).click()
    await expect(card.locator('pre')).toContainText('Applied from the proposal card.')
    // What the owner was typing stays while the card says what happened, and when it leaves.
    const box = chatPane.getByRole('textbox', { name: 'Message Polvo' })
    await box.fill('Half a thought')
    await card.getByRole('button', { name: 'Apply' }).click()
    await expect(chatPane.getByRole('status')).toHaveText('Applied. Identity changes take effect on next launch.')
    await expect(chatPane.locator('.pv-proposal-card')).toHaveCount(0, { timeout: 10_000 })
    await expect(box).toHaveValue('Half a thought')
    await expect(chatPane.getByRole('button', { name: 'Send message' })).toBeVisible()
    // A decided proposal does not come back.
    await page.reload()
    await expect(chatPane).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
    await expect(chatPane.locator('.pv-proposal-card')).toHaveCount(0)

    const soulAfter = await page.evaluate(async (id) => {
      const file = await (await fetch(`/api/v1/spaces/${id}/file?root=agents&path=polvo/SOUL.md`)).json()
      return file.text as string
    }, spaceId)
    expect(soulAfter).toBe(proposed)
  })
})
