import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page, type Route } from '@playwright/test'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
const openOverview = (page: Page) => page.getByRole('button', { name: 'Overview', exact: true }).first().click()

/** Waits until what rises has risen. The tide of the bones never ends. */
const settled = (page: Page) =>
  page.locator('.overview').evaluate((overview) =>
    Promise.all(
      overview
        .getAnimations({ subtree: true })
        .filter((rise) => rise.effect?.getComputedTiming().endTime !== Infinity)
        .map((rise) => rise.finished),
    ),
  )

/** Reloads, holds the answers back until the bones stand, and tells how far the titles below "Needs you" then move. */
async function moves(page: Page) {
  let free = () => {}
  const freed = new Promise<void>((done) => (free = done))
  const answers = /\/(activity\?since=.*|tasks|usage)$/
  const wait = async (route: Route) => {
    await freed
    await route.fallback()
  }
  const overview = page.locator('.overview')
  const tops = async () => {
    await settled(page)
    const titles = await overview.locator('h2').evaluateAll((all) => all.map((h2) => h2.getBoundingClientRect().top))
    return titles.slice(-3)
  }
  await page.route(answers, wait)
  await page.reload()
  await openOverview(page)
  await expect(overview.locator('.bones')).toHaveCount(4)
  const before = await tops()
  free()
  await expect(overview.locator('.bones')).toHaveCount(0)
  const after = await tops()
  await page.unroute(answers, wait)
  return Math.max(...after.map((top, n) => Math.abs(top - before[n])))
}
const WIDTHS = [1300, 390]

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
    /OpenCode Go\$40 a monthNo turns in this space in \w+\./,
    /OpenRouterPay per use · \$5 a monthNo turns in this space in \w+\./,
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

test('the Overview names the main agent, also when a teammate has taken its first id', async ({ page }) => {
  await signIn(page, polvo)
  await skipOnboarding(page)
  const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
  const agents = `${polvo.url}/api/v1/spaces/${spaces[0].id}/agents`
  const headers = { Origin: polvo.url }
  const renamed = await page.request.patch(`${agents}/polvo`, { headers, data: { name: 'Nexo' } })
  expect(renamed.ok()).toBe(true)
  const added = await page.request.post(agents, { headers, data: { name: 'Polvo', role: 'Helps' } })
  expect((await added.json()).id).toBe('polvo')
  await page.reload()
  await openOverview(page)
  await expect(page.locator('.overview')).toContainText('What you and Nexo finish shows here.')
})

test('a new space does not move when its answers come, also the first time', async ({ page }) => {
  await signIn(page, polvo)
  await skipOnboarding(page)
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 900 })
    await page.evaluate(() => {
      for (const key of Object.keys(localStorage)) if (key.includes('overview-')) localStorage.removeItem(key)
    })
    expect(await moves(page), `the first time at ${width} px`).toBeLessThanOrEqual(2)
    expect(await moves(page), `the next time at ${width} px`).toBeLessThanOrEqual(2)
  }
})

for (const width of WIDTHS)
  test(`agents that were added since the last visit do not move the page at ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 })
    await signIn(page, polvo)
    await skipOnboarding(page)
    await openOverview(page)
    const bones = page.locator('.overview .bones')
    await expect(page.locator('.overview')).toContainText('No account is billed to this space.')
    await expect(bones).toHaveCount(0)
    const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    for (const name of ['Nuva', 'Mia', 'Rex']) {
      const added = await page.request.post(`${polvo.url}/api/v1/spaces/${spaces[0].id}/agents`, {
        headers: { Origin: polvo.url },
        data: { name, role: 'Helps' },
      })
      expect(added.ok()).toBe(true)
    }
    expect(await moves(page)).toBeLessThanOrEqual(2)
  })

for (const width of WIDTHS)
  test(`agents that were removed since the last visit do not move the page at ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 })
    await signIn(page, polvo)
    await skipOnboarding(page)
    await openOverview(page)
    const overview = page.locator('.overview')
    await expect(overview).toContainText('No account is billed to this space.')
    await expect(overview.locator('.bones')).toHaveCount(0)
    const headers = { Origin: polvo.url }
    const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    const api = `${polvo.url}/api/v1/spaces/${spaces[0].id}`
    const ids: string[] = []
    for (const name of ['Nuva', 'Mia', 'Rex']) {
      const added = await page.request.post(`${api}/agents`, { headers, data: { name, role: 'Helps' } })
      expect(added.ok()).toBe(true)
      ids.push((await added.json()).id)
    }
    // Adding an agent over the API tells the open page nothing. Attaching a project makes it read the space again.
    const project = join(polvo.home, 'app')
    mkdirSync(project)
    const attached = await page.request.post(`${api}/projects`, { headers, data: { local_path: project, alias: 'app' } })
    expect(attached.ok()).toBe(true)
    await expect(overview).toContainText('Rex')
    // The owner leaves, and the agents are removed while the Overview is closed.
    await page.getByRole('button', { name: 'Workspace', exact: true }).first().click()
    for (const id of ids) {
      const removed = await page.request.delete(`${api}/agents/${id}`, { headers })
      expect(removed.ok()).toBe(true)
    }
    expect(await moves(page)).toBeLessThanOrEqual(2)
  })

test('the Overview opens when the browser keeps nothing', async ({ page }) => {
  await signIn(page, polvo)
  await skipOnboarding(page)
  await page.evaluate(() => {
    for (const key of Object.keys(localStorage)) if (key.includes('overview-')) localStorage.removeItem(key)
  })
  await page.addInitScript(() => {
    Storage.prototype.setItem = () => {
      throw new DOMException('The storage is full', 'QuotaExceededError')
    }
  })
  await page.reload()
  await openOverview(page)
  await expect(page.locator('.overview')).toContainText('No account is billed to this space.')
  await expect(page.locator('.overview .bones')).toHaveCount(0)
})

test.describe('with two weeks behind it', () => {
  const now = new Date()
  /** A time some days ago, where the browser is. */
  const at = (days: number, hour = 9, minute = 0) =>
    new Date(now.getFullYear(), now.getMonth(), now.getDate() - days, hour, minute).toISOString()

  // What the server answers in these tests, so that one can add to it.
  let turns: object[]
  let tasks: object[]
  let used: object[]
  let limits: object[]
  let post: (path: string, data: object) => Promise<{ id: string }>
  /** Makes a page get the answers above. An answer in `held` comes when its promise ends. */
  let answer: (page: Page) => Promise<void>
  let held: { activity?: Promise<unknown>; tasks?: Promise<unknown>; usage?: Promise<unknown> }
  /** Holds an answer back until the returned function is called. */
  const hold = (name: keyof typeof held) => {
    let release = () => {}
    held[name] = new Promise<void>((done) => (release = done))
    return release
  }
  let spaceId: string
  const turn = (agent_id: string, thread_id: string, started_at: string, ended_at?: string, more = {}) => ({
    run_id: `${thread_id}-${started_at}`,
    agent_id,
    thread_id,
    started_at,
    ended_at,
    outcome: ended_at && 'succeeded',
    limit_reached: false,
    handled: false,
    ...more,
  })
  const failed = { outcome: 'failed', error_message: '429', limit_reached: true }

  test.beforeEach(async ({ page }) => {
    await signIn(page, polvo)
    await skipOnboarding(page)
    const api = `${polvo.url}/api/v1`
    post = async (path, data) => {
      const res = await page.request.post(`${api}${path}`, { headers: { Origin: polvo.url }, data })
      expect(res.ok()).toBe(true)
      return res.json()
    }
    const { id, threads } = (await (await page.request.get(`${api}/spaces`)).json()).spaces[0]
    spaceId = id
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
    const known = [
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
    turns = known
    used = [
      { provider: 'opencode_go', alias: 'opencode_go', turns: 8, turns_without_cost: 8 },
      { provider: 'openrouter', alias: 'openrouter', turns: 5, cost_nanousd: 3.4e9, turns_without_cost: 0 },
      { provider: 'subq', alias: 'subq', turns: 3, turns_without_cost: 3 },
    ]
    limits = []
    const change = (task_id: string, title: string, status: string, at: string, more = {}) => ({
      task_id,
      title,
      status,
      actor: 'owner',
      at,
      ...more,
    })
    const by = (index: number) => {
      const { agent_id: actor, run_id, thread_id } = known[index]
      return { actor, run_id, thread_id }
    }
    tasks = [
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
    held = {}
    answer = async (page) => {
      await page.route('**/activity?since=*', async (route) => {
        await held.activity
        await route.fulfill({ json: { v: 1, space_id: id, counting_since: at(12), task_changes, turns } })
      })
      await page.route('**/spaces/*/tasks', async (route) => {
        await held.tasks
        await route.fulfill({ json: { v: 1, space_id: id, tasks } })
      })
      await page.route('**/spaces/*/usage', async (route) => {
        await held.usage
        await route.fulfill({
          json: {
            v: 1,
            space_id: id,
            month_start,
            accounts: used,
            limits,
            active_agents: [{ ...by(9), agent_id: 'polvo', task: 'Write it', started_at: known[9].started_at }],
            waiting_agents: [],
          },
        })
      })
    }
    await answer(page)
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
    await expect(overview).toContainText(/Working 1[23] min·1 assignedNow: Write the release notes/)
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

  test('a stopped chat is dismissed without a message in it, and shows again when it stops again', async ({
    page,
  }) => {
    const needs = page.locator('.overview-needs')
    const stop = turns.at(-2) as { run_id: string; thread_id: string; handled: boolean }
    let saves = false
    await page.route('**/runs/*/dismiss', (route) => {
      if (!saves) return route.fulfill({ status: 500, json: {} })
      expect(route.request().url()).toContain(`/runs/${encodeURIComponent(stop.run_id)}/dismiss`)
      stop.handled = true
      return route.fulfill({ status: 204 })
    })
    const dismiss = needs.getByRole('button', { name: 'Dismiss: Rex stopped, Fix the invoice export' })
    // The other rows wait for a decision or for work, so they have no such button.
    await expect(needs.getByRole('button', { name: /^Dismiss/ })).toHaveCount(1)
    await shots(page, 'overview-needs-dismiss')
    await dismiss.click()
    await expect(needs.getByRole('alert')).toHaveText('That was not saved, so it is still here. Try again.')
    await expect(needs.getByRole('listitem')).toHaveCount(2)

    saves = true
    await dismiss.press('Enter')
    await expect(needs.getByRole('listitem')).toHaveText([/^Renew the domain/])
    await expect(needs.getByRole('alert')).toHaveCount(0)
    await expect(needs.getByRole('heading')).toHaveText('Needs you 1')
    // The focus stays in the list.
    await expect(needs.getByRole('button', { name: /^Renew the domain/ })).toBeFocused()
    await page.reload()
    await openOverview(page)
    await expect(needs.getByRole('listitem')).toHaveText([/^Renew the domain/])

    turns.push(turn('rex', stop.thread_id, at(0, 0, 1), new Date().toISOString(), failed))
    await page.reload()
    await openOverview(page)
    await expect(needs.getByRole('listitem')).toHaveText([/^Rex stopped/, /^Renew the domain/])
  })

  test('a chat that another device started shows its title and opens, not the main chat', async ({ page }) => {
    const needs = page.locator('.overview-needs')
    await expect(needs.getByRole('listitem')).toHaveCount(2)
    const chat = await post(`/spaces/${spaceId}/threads`, { agent_id: 'nuva', title: 'Check the prices' })
    turns.push(turn('nuva', chat.id, at(0, 0, 1), new Date().toISOString(), failed))
    // Its turn makes the page load the activity again.
    await post(`/spaces/${spaceId}/commands`, {
      v: 1,
      command: 'send',
      space_id: spaceId,
      thread_id: chat.id,
      request_id: 'another-device',
      text: 'Are the prices right?',
    })
    const row = needs.getByRole('button', { name: /^Nuva stopped/ })
    await expect(row).toContainText('Nuva stopped·Check the prices')
    await row.click()
    await expect(page.getByRole('tab', { selected: true })).toHaveText('Nuva · Check the prices')
    await expect(page.getByRole('tabpanel')).toContainText('Are the prices right?')
  })

  test('a chat that is not in the list yet is looked for once, and still opens', async ({ page }) => {
    const chat = await post(`/spaces/${spaceId}/threads`, { agent_id: 'nuva', title: 'Check the prices' })
    turns.push(turn('nuva', chat.id, at(0, 0, 1), new Date().toISOString(), failed))
    let hidden = true
    let loads = 0
    const isNot = ({ id }: { id: string }) => id !== chat.id
    await page.route(/\/api\/v1\/spaces(\/[^/]+)?$/, async (route) => {
      loads++
      const json = await (await route.fetch()).json()
      if (hidden) for (const space of json.spaces ?? [json]) space.threads = space.threads?.filter(isNot)
      await route.fulfill({ json })
    })
    await page.reload()
    await openOverview(page)
    const row = page.getByRole('button', { name: /^Nuva stopped/ })
    await expect(row).toContainText('Nuva stopped·Chat')
    await page.waitForTimeout(1000)
    const settled = loads
    await page.waitForTimeout(1000)
    expect(loads).toBe(settled)
    hidden = false
    await row.click()
    await expect(page.getByRole('tab', { selected: true })).toHaveText('Nuva · Check the prices')
    // The page may still ask for the space, and the server stops after the test.
    await page.unrouteAll({ behavior: 'wait' })
  })

  test('a long list of what needs you starts with five, and keeps the focus when it opens', async ({ page }) => {
    for (let i = 1; i <= 9; i++)
      tasks.push({ id: `t${i}`, title: `Call supplier ${i}`, status: 'todo', assignee: 'mia', updated_at: at(4), comments: 0 })
    await page.reload()
    await openOverview(page)
    const needs = page.locator('.overview-needs')
    await expect(needs.getByRole('heading')).toHaveText('Needs you 11')
    await expect(needs.getByRole('listitem')).toHaveCount(5)
    await shots(page, 'overview-needs-long')
    await needs.getByRole('button', { name: 'Show all 11' }).press('Enter')
    await expect(needs.getByRole('listitem')).toHaveCount(11)
    await expect(needs.getByRole('button', { name: /^Show all/ })).toHaveCount(0)
    await expect(needs.getByRole('listitem').nth(5).locator('.overview-row')).toBeFocused()
  })

  test('shows the limits of each subscription as they are after a turn', async ({ page }) => {
    const HOUR = 3_600_000
    /** A limit that has `left` hours to go. */
    const limit = (period: string, used_percent: number, left?: number, more = {}) => ({
      period,
      used_percent,
      resets_at: left && new Date(now.getTime() + left * HOUR).toISOString(),
      read_at: now.toISOString(),
      ...more,
    })
    const billed = { billing_space_id: spaceId, currency: 'USD', models: [] }
    await page.route('**/api/v1/credentials/providers', async (route) => {
      const { accounts, ...rest } = await (await route.fetch()).json()
      const own = [
        ['claude', 'claude', 20_000],
        ['claude', 'studio', 10_000],
        ['antigravity', 'antigravity', 2_000],
        ['chatgpt_siwc', 'chatgpt', 2_000],
      ].map(([provider, alias, monthly_fee_cents]) => ({ id: alias, provider, alias, monthly_fee_cents, ...billed }))
      await route.fulfill({ json: { ...rest, accounts: [...accounts, ...own] } })
    })
    used.push(
      { provider: 'claude', alias: 'claude', turns: 52, turns_without_cost: 52 },
      { provider: 'claude', alias: 'studio', turns: 1, turns_without_cost: 1 },
    )
    await page.reload()
    await openOverview(page)
    const rows = page.locator('.overview-account')
    const claude = rows.filter({ hasText: '$200' })
    await expect(claude).toContainText('No current reading of its limits.')
    await expect(page.locator('.limit')).toHaveCount(0)
    await expect(rows.filter({ hasText: 'ChatGPT' })).toContainText('See them at chatgpt.com')

    const gemini = { models: 'Gemini' }
    const others = { models: 'Claude and GPT' }
    limits = [
      {
        provider: 'claude',
        alias: 'claude',
        windows: [
          limit('five_hours', 80, -1),
          limit('week', 29, 4.3 * 24),
          limit('week', 71, 4.3 * 24, { models: 'Fable', read_at: at(2) }),
        ],
      },
      {
        provider: 'antigravity',
        alias: 'antigravity',
        windows: [
          limit('five_hours', 1.5, 4, gemini),
          limit('five_hours', 0, 5, others),
          limit('week', 0.4, 6.5 * 24, gemini),
          limit('week', 0, undefined, others),
        ],
      },
      {
        provider: 'opencode_go',
        alias: 'opencode_go',
        windows: [limit('five_hours', 82, 0.7), limit('week', 0, 72), limit('month', 100, 25.5 * 24)],
      },
    ]
    // A turn makes the page ask again.
    await post(`/spaces/${spaceId}/commands`, {
      v: 1,
      command: 'send',
      space_id: spaceId,
      thread_id: (turns[0] as { thread_id: string }).thread_id,
      request_id: 'for-the-limits',
      text: 'Hello',
    })
    await expect(claude.locator('.limit')).toHaveText([
      /^29%WeekNow: day 3 of 7Resets \w{3} \d+ \w{3}$/,
      /^71%Fable weekAhead of even useNow: day 3 of 7Resets \w{3} \d+ \w{3}Read \w{3} \d+ \w{3}$/,
    ])
    await expect(rows.filter({ hasText: 'Antigravity' })).toContainText('$20 a month · no turns')
    await expect(rows.filter({ hasText: 'Antigravity' }).getByRole('heading')).toHaveText(['Gemini', 'Claude and GPT'])
    await expect(page.getByRole('img', { name: /^Gemini, week: under 1% used\. Now day 1 of 7/ })).toHaveText(/^<1%Week/)
    await expect(page.getByRole('img', { name: 'Claude and GPT, week: 0% used.' })).toBeVisible()
    await expect(page.getByRole('img', { name: /^Month: 100% used\. Limit reached\. Now day 6 of 3\d\. Resets / })).toBeVisible()
    await expect(rows.filter({ hasText: 'studio' })).toContainText('No current reading of its limits.')
    await shots(page, 'overview-limits')

    // Every limit stays in its row, clear of the arrow.
    const size = page.viewportSize()!
    for (const width of [320, 390, 470, 600, 700, 768, 920, 980, 1024, 1100, 1440]) {
      await page.setViewportSize({ width, height: 900 })
      const outside = await rows.evaluateAll((all) =>
        all.flatMap((row) => {
          const { left, right } = row.getBoundingClientRect()
          const arrow = row.querySelector('.overview-caret')?.getBoundingClientRect()
          if (row.querySelector('.overview-words')!.clientWidth < 100) return ['no room for the name']
          if (arrow && arrow.right < right - 20) return ['the arrow is not at the end']
          for (const { children } of row.querySelectorAll('.limit-group > ul')) {
            const tops = new Set([...children].map((gauge) => gauge.getBoundingClientRect().top))
            if (children.length === 2 && tops.size > 1) return ['two gauges are not side by side']
          }
          return [...row.querySelectorAll('.limit > *')].filter((part) => {
            const box = part.getBoundingClientRect()
            const onArrow = arrow && box.right > arrow.left && box.top < arrow.bottom && box.bottom > arrow.top
            return box.left < left || box.right > right || onArrow
          }).map((part) => part.textContent)
        }),
      )
      expect(outside, `at ${width} px`).toEqual([])
      expect(await page.evaluate(() => document.documentElement.scrollWidth), `at ${width} px`).toBeLessThanOrEqual(width)
    }
    await page.setViewportSize(size)

    // The limits belong to the row, which opens the account.
    await claude.scrollIntoViewIfNeeded()
    const { x, y } = (await claude.locator('.gauge').first().boundingBox())!
    await page.mouse.click(x + 30, y + 30)
    await expect(page.getByRole('dialog')).toContainText('Claude')
  })

  /** Opens the page as a tab that knows nothing yet does, with the three answers held back. */
  async function openWaiting(page: Page) {
    // The page remembers how much needed the owner.
    await expect(page.getByRole('heading', { name: 'Needs you 2' })).toBeVisible()
    // And how high each section was, from the moment it is there.
    await expect(page.locator('.overview .bones')).toHaveCount(0)
    const free = { activity: hold('activity'), tasks: hold('tasks'), usage: hold('usage') }
    await page.reload()
    await openOverview(page)
    return free
  }

  for (const order of [
    ['usage', 'tasks', 'activity'],
    ['activity', 'tasks', 'usage'],
    ['tasks', 'activity', 'usage'],
  ] as const)
    test(`each section comes when its own answers do: ${order.join(', then ')}`, async ({ page }) => {
      const free = await openWaiting(page)
      const overview = page.locator('.overview')
      await expect(overview.locator('.bones')).toHaveCount(4)
      await expect(overview.getByRole('status')).toHaveText('Loading the Overview…')
      // What is known before any answer is there already.
      await expect(overview.locator('.bones h2')).toHaveText(['Needs you', 'Agents', 'Last 14 days', /^\w+$/])
      await expect(overview.locator('.bones .overview-date')).toHaveCount(14)

      const there = new Set<string>()
      for (const name of order) {
        free[name]()
        there.add(name)
        const shown = (...needs: string[]) => (needs.every((need) => there.has(need)) ? 1 : 0)
        const [days, agents, month] = [shown('activity', 'tasks'), shown('usage', 'tasks'), shown('usage')]
        await expect(overview.locator('.bones')).toHaveCount(4 - 2 * days - agents - month)
        await expect(overview.getByRole('heading', { name: 'Needs you 2' })).toHaveCount(days)
        await expect(overview.getByRole('group', { name: 'Tasks done and agent work, by day' })).toHaveCount(days)
        await expect(overview.getByRole('heading', { name: 'Agents 1 working' })).toHaveCount(agents)
        await expect(overview.getByText('$43.40')).toHaveCount(month)
      }
      await expect(overview.getByRole('status')).toBeEmpty()
      await expect(overview.getByRole('alert')).toHaveCount(0)
    })

  test('an answer that fails takes only its own sections with it', async ({ page }) => {
    await page.route('**/activity?since=*', (route) => route.fulfill({ status: 500, json: {} }))
    await page.reload()
    await openOverview(page)
    const overview = page.locator('.overview')
    await expect(overview.getByRole('alert')).toHaveText([
      /What waits for you did not load/,
      /The last 14 days did not load/,
    ])
    await expect(overview.getByRole('heading', { name: 'Agents 1 working' })).toBeVisible()
    await expect(overview.getByText('$43.40')).toBeVisible()
    await expect(overview.locator('.bones')).toHaveCount(0)
    await expect(overview.getByRole('status')).toBeEmpty()
  })

  for (const [what, url] of [
    ['proposals', '**/proposals'],
    ['the space', /\/api\/v1\/spaces\/[^/]+$/],
  ] as const)
    test(`when ${what} did not load, nothing says that nothing waits`, async ({ page }) => {
      await page.route(url, (route) =>
        route.request().method() === 'GET' ? route.fulfill({ status: 500, json: {} }) : route.continue(),
      )
      await page.reload()
      await openOverview(page)
      const overview = page.locator('.overview')
      await expect(overview.getByRole('alert')).toHaveText(/What waits for you did not load/)
      await expect(overview.getByRole('group', { name: 'Tasks done and agent work, by day' })).toBeVisible()
      await expect(overview.getByText('Nothing stopped')).toHaveCount(0)
    })

  test('the bones stand where the sections come', async ({ page }) => {
    const free = await openWaiting(page)
    const overview = page.locator('.overview')
    const places = (selector: string) =>
      overview.locator(selector).evaluateAll((parts) =>
        parts.map((part) => {
          const { x, y, width, height } = part.getBoundingClientRect()
          return [x, y, width, height].map(Math.round)
        }),
      )
    // The box of what needs the owner is as high as it was at the last visit.
    const same = ['.overview-needs', '.overview-needs .overview-row', 'h2', '.overview-band', '.overview-axis']
    await expect(overview.locator('.bones')).toHaveCount(4)
    // The page rises as it opens, and so does what comes.
    await settled(page)
    const before = await Promise.all(same.map(places))
    for (const name of ['usage', 'tasks', 'activity'] as const) free[name]()
    await expect(overview.locator('.bones')).toHaveCount(0)
    await settled(page)
    const after = await Promise.all(same.map(places))
    expect(after).toEqual(before)
  })

  for (const more of [0, 9])
    test(`the page does not move when the answers come, with ${2 + more} that need you`, async ({ page }) => {
      for (let i = 1; i <= more; i++)
        tasks.push({ id: `t${i}`, title: `Call supplier ${i} about the order`, status: 'todo', assignee: 'mia', updated_at: at(4), comments: 0 })
      for (const width of WIDTHS) {
        await page.setViewportSize({ width, height: 900 })
        await page.reload()
        await openOverview(page)
        await expect(page.getByRole('heading', { name: `Needs you ${2 + more}` })).toBeVisible()
        await expect(page.locator('.overview .bones')).toHaveCount(0)
        expect(await moves(page), `at ${width} px`).toBeLessThanOrEqual(2)

        // What was opened is folded again at the next visit.
        await page.locator('.overview-day:enabled').last().click()
        if (more) await page.getByRole('button', { name: /^Show all/ }).click()
        await expect(page.locator('.overview-picked')).toBeVisible()
        expect(await moves(page), `at ${width} px, after it was unfolded`).toBeLessThanOrEqual(2)
      }
    })

  test('a height from a window of another width is not used', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 900 })
    await page.reload()
    await openOverview(page)
    await expect(page.getByRole('heading', { name: 'Needs you 2' })).toBeVisible()
    await expect(page.locator('.overview .bones')).toHaveCount(0)
    // The Overview is closed while the window changes, or it would be measured again.
    await page.reload()
    await expect(page.locator('.overview')).toHaveCount(0)
    await page.setViewportSize({ width: 1300, height: 900 })
    // As at a first visit: only by the line under the chart that says since when the tasks are counted.
    expect(await moves(page)).toBeLessThan(26)
  })

  test('with reduced motion the bones still wait a blink, so a fast answer does not flash them', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' })
    const free = await openWaiting(page)
    const bones = page.locator('.overview .bones')
    await expect(bones).toHaveCount(4)
    expect(await bones.first().evaluate((part) => getComputedStyle(part).animationDelay)).toBe('0.15s')
    for (const name of ['usage', 'tasks', 'activity'] as const) free[name]()
    await expect(bones).toHaveCount(0)
  })
})

test('Polvo asks for the spaces, the open space and the accounts while it connects, and waits for the accounts', async ({
  page,
}) => {
  await signIn(page, polvo)
  await skipOnboarding(page)
  let connect = () => {}
  let giveAccounts = () => {}
  const connected = new Promise<void>((done) => (connect = done))
  const accounts = new Promise<void>((done) => (giveAccounts = done))
  await page.route('**/api/v1/health', async (route) => {
    await connected
    await route.continue()
  })
  await page.route('**/api/v1/credentials/providers', async (route) => {
    await accounts
    await route.continue()
  })
  const asked = ['spaces', 'spaces/*', 'credentials/providers'].map((path) => page.waitForRequest(`**/api/v1/${path}`))
  await page.reload()
  await Promise.all(asked)
  await expect(page.getByRole('status')).toHaveText('Connecting to Polvo…')

  // Accounts that are not there yet are not accounts that did not load.
  connect()
  await expect(page.getByRole('status')).toHaveText('Loading accounts…')
  giveAccounts()
  await openOverview(page)
  await expect(page.locator('.overview')).toContainText('No account is billed to this space.')
  await expect(page.locator('.overview').getByRole('alert')).toHaveCount(0)
})
