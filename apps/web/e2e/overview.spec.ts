import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
const openOverview = (page: Page) => page.getByRole('button', { name: 'Overview', exact: true }).first().click()

test.beforeEach(async () => {
  polvo = await startPolvo(4289, 40)
})

test.afterEach(async () => {
  await polvo?.stop()
})

test('the Overview shows no total while the accounts are unknown, and keeps them when a reload fails', async ({
  page,
}) => {
  const headers = { Origin: polvo.url }
  await signIn(page, polvo)
  const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
    headers,
    data: { root_path: join(polvo.home, 'studio'), name: 'Studio' },
  })
  expect(created.ok()).toBe(true)
  const { id } = await created.json()
  for (const [provider, monthly_fee_cents] of [
    ['opencode_go', 4000],
    ['openrouter', 500],
  ]) {
    const added = await page.request.post(`${polvo.url}/api/v1/credentials/providers`, {
      headers,
      data: { provider, alias: provider, secret: 'made-up', billing_space_id: id, monthly_fee_cents },
    })
    expect(added.ok()).toBe(true)
  }

  let failing = true
  let failures = 0
  await page.route('**/api/v1/credentials/providers', (route) => {
    if (!failing) return route.continue()
    failures++
    return route.fulfill({ status: 500, json: {} })
  })
  const usage = page.waitForResponse((res) => res.url().endsWith('/usage') && res.ok())
  await page.reload()
  await usage
  await openOverview(page)
  const overview = page.locator('.overview')
  await expect(overview.getByRole('alert')).toContainText('The costs did not load')
  await expect(overview).not.toContainText('$')
  await expect(overview).not.toContainText('No account is billed')
  await shots(page, 'overview-accounts-failed')

  // The accounts load again when the window gets the focus back.
  failing = false
  await page.evaluate(() => window.dispatchEvent(new Event('focus')))
  await expect(overview).toContainText('Fees$45.00')
  await expect(overview.locator('.overview-account')).toHaveText([
    /OpenCode Go\$40 a month · no turns/,
    /OpenRouterPay per use · \$5 a month · no turns/,
  ])
  await shots(page, 'overview-fees')

  failing = true
  failures = 0
  await page.evaluate(() => window.dispatchEvent(new Event('focus')))
  await expect.poll(() => failures).toBeGreaterThan(0)
  await expect(overview).toContainText('Fees$45.00')
})

test('a new space says that nothing happened yet, and then shows what does', async ({ page }) => {
  await signIn(page, polvo)
  await skipOnboarding(page)
  await openOverview(page)
  const overview = page.locator('.overview')
  await expect(overview.getByRole('heading', { level: 1 })).toHaveText('Overview of My space')
  for (const text of [
    'Nothing stopped. Nothing to approve.',
    'Free·nothing assigned',
    'No tasks yet. Write the first one down.',
    'No task done yet',
    'No agent has worked in the last 14 days.',
    'No account is billed to this space.',
  ])
    await expect(overview).toContainText(text)
  await expect(overview.locator('.overview-day')).toHaveCount(0)
  await shots(page, 'overview-new-space')

  // One real turn and one task that the owner finishes.
  const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
  const tasks = `${polvo.url}/api/v1/spaces/${spaces[0].id}/tasks`
  const folder = join(polvo.home, 'Polvo/My space/tasks/menu')
  mkdirSync(folder, { recursive: true })
  writeFileSync(join(folder, 'menu.md'), '---\nstatus: todo\n---\n# Update the menu\n')
  expect((await page.request.get(tasks)).ok()).toBe(true)
  await page.getByRole('button', { name: 'Tasks', exact: true }).first().click()
  await page.getByRole('button', { name: /^Status of Update the menu/ }).click()
  await page.locator('.menu:popover-open').getByRole('button', { name: 'Done', exact: true }).click()
  await page.getByRole('button', { name: 'Workspace', exact: true }).first().click()
  await page.getByRole('textbox', { name: /message/i }).first().fill('Hello')
  await page.keyboard.press('Enter')
  await openOverview(page)
  await expect(overview).toContainText('1 task done0 by agents, 1 by you')
  await expect(overview).toContainText('of agent work1 turn')
  await expect(overview).toContainText(/Counting since today, \d+ \w+\. The days before are left open/)
  await expect(overview.locator('.overview-day:disabled')).toHaveCount(13)
  await shots(page, 'overview-first-day')
})

test.describe('with two weeks behind it', () => {
  const now = new Date()
  /** A time some days ago, where the browser is. */
  const at = (days: number, hour = 9, minute = 0) =>
    new Date(now.getFullYear(), now.getMonth(), now.getDate() - days, hour, minute).toISOString()

  test.beforeEach(async ({ page }) => {
    await signIn(page, polvo)
    await skipOnboarding(page)
    const api = `${polvo.url}/api/v1`
    const post = async (path: string, data: object) => {
      const res = await page.request.post(`${api}${path}`, { headers: { Origin: polvo.url }, data })
      expect(res.ok()).toBe(true)
      return res.json()
    }
    const { id, threads } = (await (await page.request.get(`${api}/spaces`)).json()).spaces[0]
    for (const name of ['Nuva', 'Mia', 'Rex']) await post(`/spaces/${id}/agents`, { name, role: 'Helps' })
    const invoice = await post(`/spaces/${id}/threads`, { agent_id: 'rex', title: 'Fix the invoice export' })
    const offers = await post(`/spaces/${id}/threads`, { agent_id: 'nuva', title: 'Compare the hosting offers' })
    for (const [provider, monthly_fee_cents] of [
      ['opencode_go', 4000],
      ['openrouter', 0],
      ['subq', 0],
    ] as const)
      await post('/credentials/providers', {
        provider,
        alias: provider,
        secret: 'made-up',
        billing_space_id: id,
        monthly_fee_cents,
      })

    const main = threads[0].id
    const turn = (agent_id: string, thread_id: string, started_at: string, ended_at?: string, more = {}) => ({
      run_id: `${thread_id}-${started_at}`,
      agent_id,
      thread_id,
      started_at,
      ended_at,
      outcome: ended_at && 'succeeded',
      limit_reached: false,
      ...more,
    })
    const failed = { outcome: 'failed', error_message: '429', limit_reached: true }
    const turns = [
      turn('polvo', main, at(12), at(12, 9, 35)),
      turn('nuva', offers.id, at(11), at(11, 9, 10)),
      turn('polvo', main, at(8), at(8, 9, 50)),
      turn('nuva', offers.id, at(8, 10), at(8, 10, 20)),
      turn('polvo', main, at(7), at(7, 9, 45), { outcome: 'failed', error_message: 'It broke' }),
      turn('nuva', offers.id, at(4), at(4, 9, 30)),
      turn('polvo', main, at(3), at(3, 9, 55)),
      turn('rex', invoice.id, at(1), at(1, 9, 40)),
      turn('rex', invoice.id, at(1, 10), at(1, 10, 12), failed),
      turn('polvo', main, new Date(now.getTime() - 12 * 60_000).toISOString()),
    ]
    const change = (task_id: string, title: string, status: string, at: string, more = {}) => ({
      task_id,
      title,
      status,
      actor: 'owner',
      at,
      ...more,
    })
    const by = (index: number) => {
      const { agent_id: actor, run_id, thread_id } = turns[index]
      return { actor, run_id, thread_id }
    }
    const tasks = [
      { id: 'domain', title: 'Renew the domain', status: 'doing', updated_at: at(6), comments: 0 },
      { id: 'notes', title: 'Write the release notes', status: 'doing', assignee: 'polvo', updated_at: at(0), comments: 0 },
      { id: 'letter', title: 'Draft the newsletter', status: 'todo', assignee: 'mia', updated_at: at(1), comments: 0 },
      { id: 'faq', title: 'Answer the common questions', status: 'todo', updated_at: at(1), comments: 0 },
      { id: 'menu', title: 'Update the menu', status: 'done', updated_at: at(8), comments: 0 },
      { id: 'logo', title: 'Pick a logo', status: 'done', updated_at: at(8), comments: 0 },
    ]
    const task_changes = [
      change('menu', 'Update the menu', 'todo', at(9)),
      change('trip', 'Book the trip', 'done', at(3, 12)),
      change('menu', 'Update the menu', 'done', at(8, 9, 40), by(2)),
      change('logo', 'Pick a logo', 'done', at(8, 14)),
      change('trip', 'Book the trip', 'deleted', at(2)),
      change('domain', 'Renew the domain', 'doing', at(6)),
      change('notes', 'Write the release notes', 'doing', at(0, 0, 1), by(9)),
    ]
    const month_start = new Date(now.getFullYear(), now.getMonth(), 1, 12).toISOString()
    await page.route('**/activity?since=*', (route) =>
      route.fulfill({ json: { v: 1, space_id: id, counting_since: at(12), task_changes, turns } }),
    )
    await page.route('**/spaces/*/tasks', (route) => route.fulfill({ json: { v: 1, space_id: id, tasks } }))
    await page.route('**/spaces/*/usage', (route) =>
      route.fulfill({
        json: {
          v: 1,
          space_id: id,
          month_start,
          accounts: [
            { provider: 'opencode_go', alias: 'opencode_go', turns: 8, turns_without_cost: 8 },
            { provider: 'openrouter', alias: 'openrouter', turns: 5, cost_nanousd: 3.4e9, turns_without_cost: 0 },
            { provider: 'subq', alias: 'subq', turns: 3, turns_without_cost: 3 },
          ],
          active_agents: [{ ...by(9), agent_id: 'polvo', task: 'Write it', started_at: turns[9].started_at }],
          waiting_agents: [],
        },
      }),
    )
    await page.reload()
    await openOverview(page)
  })

  test('a day is picked with the mouse or the keys, and Escape goes back', async ({ page }) => {
    const overview = page.locator('.overview')
    await expect(overview).toContainText('3 tasks done1 by agents, 2 by you')
    await expect(overview).toContainText('2 did not finish')
    await expect(overview).toContainText('Counting since')
    await shots(page, 'overview')

    const days = overview.locator('.overview-day')
    // Two weeks of days are one stop of the Tab key.
    await expect(overview.locator('.overview-day[tabindex="0"]')).toHaveCount(1)
    await days.last().focus()
    for (let i = 0; i < 8; i++) await page.keyboard.press('ArrowLeft')
    await expect(days.nth(5)).toBeFocused()
    await expect(days.nth(5)).toHaveAccessibleName(/: 2 tasks done, 1 h 10 min of agent work$/)
    await page.keyboard.press('Enter')
    await expect(days.nth(5)).toHaveAttribute('aria-pressed', 'true')
    const picked = overview.locator('.overview-picked')
    await expect(picked).toContainText('2 tasks done · 1 h 10 min of work in 2 turns')
    await expect(picked.getByRole('listitem')).toHaveText([
      /Pick a logoDone by you/,
      /Update the menuDone by Polvo · 50 min in 1 chat/,
      /Polvo·Main chat1 turn50 min/,
      /Nuva·Compare the hosting offers1 turn20 min/,
    ])
    await shots(page, 'overview-day')
    await page.keyboard.press('Escape')
    await expect(picked).toHaveCount(0)
    await expect(days.nth(5)).toBeFocused()

    // A deleted task leads nowhere.
    await days.nth(10).click()
    await expect(picked.getByRole('listitem').first()).toContainText('Book the trip·deleted')
    await expect(picked.getByRole('listitem').first().getByRole('button')).toHaveCount(0)
    await picked.getByRole('button', { name: 'All 14 days' }).click()
    await expect(picked).toHaveCount(0)
    // Before the counting, and nobody worked.
    await expect(days.nth(0)).toBeDisabled()
  })

  test('each row opens what it is about', async ({ page }) => {
    const overview = page.locator('.overview')
    const needs = overview.locator('.overview-needs')
    await expect(needs.getByRole('listitem')).toHaveText([
      /Rex stopped·Fix the invoice exportLimit reached\. Reply to carry on\./,
      /Renew the domain·in doing for \d daysNobody has worked on it since \w+\./,
    ])
    await expect(overview).toContainText('Working 12 min·1 assignedNow: Write the release notes')
    await expect(overview).toContainText('Free·1 assignedNext: Draft the newsletter')
    await expect(overview).toContainText('4 open tasks·2 with nobody assigned')
    await expect(overview).toContainText('Not in the total: SubQ. It does not say what a reply costs.')
    await expect(overview.locator('.overview-total')).toHaveText('$43.40')

    await needs.getByRole('button', { name: /^Rex stopped/ }).click()
    await expect(page.getByRole('tab', { selected: true })).toHaveText('Rex · Fix the invoice export')
    await openOverview(page)
    await needs.getByRole('button', { name: /^Renew the domain/ }).click()
    await expect(page.locator('.overview')).toHaveCount(0)
    await openOverview(page)
    await overview.getByRole('button', { name: /^OpenRouter/ }).click()
    const editor = page.getByRole('dialog')
    await expect(editor).toContainText('OpenRouter')
    // It opens once, not each time that Settings does.
    await page.keyboard.press('Escape')
    await expect(editor).toHaveCount(0)
    await openOverview(page)
    await overview.getByRole('button', { name: /open tasks/ }).click()
    await expect(page.locator('.overview')).toHaveCount(0)
    await expect(page.locator('[data-task]').first()).toBeVisible()
    await page.getByRole('button', { name: 'Settings', exact: true }).first().click()
    await expect(page.locator('.settings')).toBeVisible()
    await expect(editor).toHaveCount(0)
  })
})
