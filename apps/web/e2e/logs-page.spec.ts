import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

const TRACE = /\/runs\/[^/]+\/trace$/
const nav = (page: Page) => page.getByRole('navigation', { name: 'Main' })
const openLogs = async (page: Page) => {
  await nav(page).getByRole('button', { name: 'Settings' }).click()
  await page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: 'Logs' }).click()
}
const rows = (page: Page) => page.getByRole('complementary', { name: 'Turns' }).locator('[data-turn]')
const turn = (page: Page) => page.getByRole('region', { name: 'Turn', exact: true })
const title = (page: Page) => turn(page).getByRole('heading', { level: 1 })

// The tests share a server and a page, and each makes what it needs, so that it also runs alone.
test.describe('Logs', () => {
  let polvo: Polvo
  let page: Page
  let delegated = false

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4371, 20)
    page = await (await browser.newContext({ viewport: { width: 1300, height: 900 } })).newPage()
    await signIn(page, polvo)
    await skipOnboarding(page)
    await expect(page.getByRole('region', { name: 'Chat with Polvo' })).toBeVisible({ timeout: 10_000 })
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  test('says that a new space has no turns, and what is kept', async () => {
    await openLogs(page)
    await expect(page.getByRole('heading', { name: 'Logs' })).toBeVisible()
    await expect(page.getByText('No turns yet', { exact: true })).toBeVisible()
    await expect(page.getByText(/^Polvo keeps every turn: .* main chat cannot be deleted\.$/)).toBeVisible()
  })

  /** Adds Ada, and has the chat give her a turn. */
  const askAda = async () => {
    delegated = true
    await page.evaluate(async () => {
      const { spaces } = await (await fetch('/api/v1/spaces')).json()
      const headers = { 'Content-Type': 'application/json' }
      await fetch(`/api/v1/spaces/${spaces[0].id}/agents`, { method: 'POST', headers, body: '{"name":"Ada"}' })
    })
    await page.reload()
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await chat.getByRole('textbox', { name: 'Message Polvo' }).fill('delegate to ada: ![x](https://images.example/x.png)\nsecond line\nthird line')
    await chat.getByRole('button', { name: 'Send message' }).click()
  }
  /** The turns that the tests read: the chat's, the one it gave to Ada, and the chat's with her answer. */
  const needsTurns = async () => {
    if (delegated) return
    await askAda()
    await openLogs(page)
    await expect(rows(page)).toHaveText([/Done/, /Done/, /Done/])
    await nav(page).getByRole('button', { name: 'Workspace' }).click()
  }

  test('a turn in the chat leads to its trace, with the turn it gave to a teammate', async () => {
    await askAda()
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await chat.getByRole('button', { name: 'Log of this turn' }).first().click()

    await expect(title(page)).toHaveText(/^Done in /)
    await expect(title(page)).toBeFocused()
    await expect(page).toHaveTitle(/^Settings · /)
    await expect(page.getByRole('button', { name: 'Logs' })).toHaveAttribute('aria-current', 'page')
    const happened = turn(page).getByRole('list', { name: 'What happened' })
    await expect(happened.getByRole('listitem').first()).toContainText('You')
    await expect(happened).toContainText('scripted-v1')
    const call = happened.getByRole('button', { name: /^Delegate task/ })
    await call.click()
    await expect(call).toHaveAttribute('aria-expanded', 'true')
    // Plain text: the Markdown of a tool's input draws nothing.
    await expect(happened).toContainText('task: ![x](https://images.example/x.png)')
    await expect(happened.locator('.trace-details img')).toHaveCount(0)
    // The owner's message is as typed, as in the chat: its lines are kept, and it draws nothing that loads.
    const asked = happened.locator('.trace-said').first()
    await expect(asked).toHaveText('delegate to ada: ![x](https://images.example/x.png)\nsecond line\nthird line', {
      useInnerText: true,
    })
    await expect(asked.locator('img, a')).toHaveCount(0)
    await shots(page, 'logs-trace')

    const given = happened.locator('[data-turn]')
    await expect(given).toContainText('Done')
    await given.press('Enter')
    await expect(happened.getByRole('listitem').first()).toContainText('task')
    await expect(title(page)).toBeFocused()
    // Back at the turn before, as it was left, on the row that led away.
    await page.keyboard.press('Escape')
    await expect(call).toHaveAttribute('aria-expanded', 'true')
    await expect(given).toBeFocused()
    await turn(page).getByRole('button', { name: 'Open chat' }).click()
    await expect(chat).toBeVisible()
  })

  test('lists the turns, and Escape gives the focus back to the row', async () => {
    await needsTurns()
    await openLogs(page)
    await expect(rows(page).first()).toContainText(/Done.*tokens/)
    await rows(page).first().press('Enter')
    await expect(title(page)).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(turn(page)).toHaveCount(0)
    await expect(rows(page).first()).toBeFocused()
  })

  test('loads no remote image in the log of a chat that holds text from outside', async () => {
    await needsTurns()
    await openLogs(page)
    const thread = /\/threads\/[^/?]+$/
    const task = turn(page).locator('.trace-said').first()
    const teammate = rows(page).filter({ hasText: 'Ada' })
    // As the server says it of the chat, and when it says nothing.
    for (const outside of [true, undefined]) {
      await page.route(thread, async (route) => {
        if (outside === undefined) return route.fulfill({ status: 500, body: '' })
        const chat = await (await route.fetch()).json()
        await route.fulfill({ json: { ...chat, outside } })
      })
      // Ada's task names an image.
      await teammate.click()
      await expect(task.getByRole('link', { name: 'https://images.example/x.png' })).toBeVisible()
      await expect(task.locator('img')).toHaveCount(0)
      await page.keyboard.press('Escape')
      await page.unroute(thread)
    }
    await teammate.click()
    await expect(task.locator('img')).toHaveCount(1)
    await page.keyboard.press('Escape')
  })

  test('says when a turn did not load, and tries again', async () => {
    await needsTurns()
    await openLogs(page)
    await page.route(TRACE, (route) => route.fulfill({ status: 500, body: '' }))
    await rows(page).first().click()
    await expect(turn(page).getByText('This turn did not load')).toBeVisible()
    await page.unroute(TRACE)
    await turn(page).getByRole('button', { name: 'Try again' }).click()
    await expect(title(page)).toHaveText(/^Done in /)
  })

  test('older turns take the focus of the button that showed them', async () => {
    await needsTurns()
    await page.route(/\/activity\?/, async (route) => {
      const answer = await (await route.fetch()).json()
      const at = (n: number) => new Date(Date.now() - (150 - n) * 60_000).toISOString()
      const turns = Array.from({ length: 150 }, (_, n) => ({
        ...answer.turns[0],
        run_id: `run_${n}`,
        started_at: at(n),
        ended_at: at(n),
      }))
      await route.fulfill({ json: { ...answer, turns } })
    })
    await page.reload()
    await openLogs(page)
    await expect(rows(page)).toHaveCount(100)
    await page.getByRole('button', { name: 'Show older turns' }).press('Enter')
    await expect(rows(page)).toHaveCount(150)
    await expect(rows(page).nth(100)).toBeFocused()

    // Who scrolls up while they load is left there.
    await page.reload()
    await openLogs(page)
    await expect(rows(page)).toHaveCount(100)
    let load = () => {}
    const loading = new Promise<void>((done) => (load = done))
    await page.route(/\/activity\?/, async (route) => {
      await loading
      await route.fallback()
    })
    await page.getByRole('button', { name: 'Show older turns' }).click()
    await expect(page.getByRole('button', { name: 'Loading older turns…' })).toBeFocused()
    await rows(page).first().scrollIntoViewIfNeeded()
    await expect(rows(page).first()).toBeInViewport()
    load()
    await expect(rows(page)).toHaveCount(150)
    await expect(rows(page).first()).toBeInViewport()
    await expect(rows(page).nth(100)).not.toBeFocused()
    await page.unroute(/\/activity\?/)
    await page.reload()
    await openLogs(page)
  })

  test('a long turn that failed says its whole cost and why it stopped, and stays in its place', async () => {
    await needsTurns()
    await openLogs(page)
    await page.route(TRACE, async (route) => {
      const trace = await (await route.fetch()).json()
      const code = 'x'.repeat(200)
      const error = { code, message: `\u202Ereversed ${'long '.repeat(600)}` }
      const used = { ...trace.used, models: ['\u202Eone', 'two'], cost_nanousd: 6_200_000_000, estimated: false, without_cost: 0 }
      const turn = { ...trace.turn, outcome: 'failed', status: 'failed', error }
      await route.fulfill({ json: { ...trace, turn, used, left_out: { ...trace.left_out, usage: 120 } } })
    })
    await rows(page).first().click()
    await expect(turn(page)).toContainText('Cost$6.20Models')
    await expect(turn(page)).toContainText('Not shown from before: 120 answers of a model.')
    const why = turn(page).locator('.trace-error')
    await expect(why.getByRole('button', { name: 'Show all' })).toBeVisible()
    expect((await why.boundingBox())!.height).toBeLessThan(400)
    for (const width of [390, 800, 1300]) {
      await page.setViewportSize({ width, height: 900 })
      expect(await page.locator('.trace').evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0)
    }
    // The name that turns its own direction stays before the one after it.
    const models = turn(page).locator('.trace-facts bdi')
    expect((await models.nth(0).boundingBox())!.x).toBeLessThan((await models.nth(1).boundingBox())!.x)
    await page.unroute(TRACE)
    await page.keyboard.press('Escape')
  })

  test('on a phone the turn fills the screen, and Back leads to its row', async () => {
    await needsTurns()
    await openLogs(page)
    await rows(page).first().click()
    await page.setViewportSize({ width: 390, height: 844 })
    const back = turn(page).getByRole('button', { name: 'Back to turns' })
    await expect(rows(page).first()).toBeHidden()
    await expect(page.getByRole('navigation', { name: 'Settings sections' })).toBeHidden()
    expect(await page.locator('.trace').evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0)
    await back.click()
    await expect(rows(page).first()).toBeFocused()

    // The row of sections still shows where the owner is after a turn filled the screen.
    const pages = page.getByRole('navigation', { name: 'Main' })
    await pages.getByRole('button', { name: 'Tasks' }).click()
    await pages.getByRole('button', { name: 'Settings' }).click()
    const tab = page.getByRole('button', { name: 'Logs' })
    await expect(tab).toBeInViewport({ ratio: 1 })
    await rows(page).first().click()
    await back.click()
    await expect(tab).toBeInViewport({ ratio: 1 })
  })

  test("shows the files of the owner's message as the chat does", async () => {
    await page.setViewportSize({ width: 1300, height: 900 })
    await needsTurns()
    await nav(page).getByRole('button', { name: 'Workspace' }).click()
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const png = Buffer.from(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
      'base64',
    )
    await chat.locator('input[type="file"]').setInputFiles([
      { name: 'dot.png', mimeType: 'image/png', buffer: png },
      { name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('notes') },
    ])
    await chat.getByRole('textbox', { name: 'Message Polvo' }).fill('two files')
    await chat.getByRole('button', { name: 'Send message' }).click()
    await expect(chat.locator('.pv-content-agent-message').last()).toContainText('Acknowledged: two files')
    await chat.getByRole('button', { name: 'Log of this turn' }).last().click()

    const files = turn(page).getByRole('list', { name: 'Attached files' })
    await expect(files).toContainText('notes.txt')
    await expect(turn(page).locator('.trace-said').first()).toHaveText('two files')
    await shots(page, 'logs-files')
    await files.getByRole('button', { name: 'Open dot.png' }).click()
    const picture = page.getByRole('dialog', { name: 'dot.png' })
    await expect(picture).toBeVisible()
    // Escape closes the picture, and the turn stays.
    await page.keyboard.press('Escape')
    await expect(picture).toHaveCount(0)
    await expect(files).toBeVisible()
  })

  /** Sends a message in the chat and opens the log of its turn. */
  const logOf = async (text: string) => {
    await needsTurns()
    await nav(page).getByRole('button', { name: 'Workspace' }).click()
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const logs = chat.getByRole('button', { name: 'Log of this turn' })
    await expect(logs.first()).toBeVisible()
    const before = await logs.count()
    await chat.getByRole('textbox', { name: 'Message Polvo' }).fill(text)
    await chat.getByRole('button', { name: 'Send message' }).click()
    await expect(logs).toHaveCount(before + 1)
    await logs.last().click()
    await expect(title(page)).toHaveText(/^Done in /)
  }
  /** The owner's message in the open turn, its fade and its button. */
  const asked = () => {
    const entry = turn(page).getByRole('list', { name: 'What happened' }).getByRole('listitem').first()
    return {
      text: entry.locator('.trace-said'),
      fade: () => entry.locator('.trace-said').evaluate((el) => getComputedStyle(el).maskImage !== 'none'),
      more: entry.getByRole('button', { name: /^Show (all|less)$/ }),
    }
  }

  test('folds no text that fits, also when it is long', async () => {
    // Wide enough that the turn has its full width, whatever stands beside it.
    const wide = { width: 1600, height: 900 }
    await page.setViewportSize(wide)
    await logOf('word '.repeat(220).trim())
    const { text, fade, more } = asked()
    await expect(text).toContainText('word word')
    await expect(more).toHaveCount(0)
    expect(await fade()).toBe(false)
    await shots(page, 'logs-fits')

    // On a phone the same paragraph is higher than the cut, and on the wide screen again not.
    await page.setViewportSize({ width: 390, height: 844 })
    await expect(more).toHaveText('Show all')
    expect(await fade()).toBe(true)
    await page.setViewportSize(wide)
    await expect(more).toHaveCount(0)
    expect(await fade()).toBe(false)
    await page.setViewportSize({ width: 1300, height: 900 })
  })

  test('folds a text that is higher than the cut, and opens it in place', async () => {
    await logOf('word '.repeat(600).trim())
    const { text, fade, more } = asked()
    await expect(more).toHaveText('Show all')
    expect(await fade()).toBe(true)
    const folded = (await text.boundingBox())!
    await shots(page, 'logs-folded')
    await more.click()
    await expect(more).toHaveText('Show less')
    expect(await fade()).toBe(false)
    const whole = (await text.boundingBox())!
    expect(whole.y).toBe(folded.y)
    expect(whole.height).toBeGreaterThan(folded.height)
  })

  test('folds an answer once a picture that loads late makes it higher than the cut', async () => {
    let load = () => {}
    const loading = new Promise<void>((done) => (load = done))
    await page.route('https://images.example/tall.svg', async (route) => {
      await loading
      const body = '<svg xmlns="http://www.w3.org/2000/svg" width="200" height="600"/>'
      await route.fulfill({ contentType: 'image/svg+xml', body })
    })
    await logOf('![tall](https://images.example/tall.svg)')
    const answer = turn(page).getByRole('listitem').filter({ has: page.locator('.trace-said img') })
    const more = answer.getByRole('button', { name: 'Show all' })
    await expect(answer).toHaveCount(1)
    await expect(more).toHaveCount(0)
    load()
    await expect(more).toBeVisible()
    await page.unroute('https://images.example/tall.svg')
  })

  test('asks once whether the chat holds text from outside, while its turn goes on', async () => {
    let again = false
    let chats = 0
    let chat = ''
    await needsTurns()
    // As a turn that has started and not ended.
    await page.route(TRACE, async (route) => {
      const trace = await (await route.fetch()).json()
      // A later answer says so, which shows when the page has it.
      if (again) trace.messages[0].text = 'loaded again'
      chat = `/threads/${trace.turn.thread_id}`
      await route.fulfill({ json: { ...trace, turn: { ...trace.turn, outcome: undefined, status: 'running' } } })
    })
    page.on('request', (request) => {
      if (chat && new URL(request.url()).pathname.endsWith(chat)) chats += 1
    })
    // From the chat, which is on the page already and does not load again for an event.
    await nav(page).getByRole('button', { name: 'Workspace' }).click()
    await page.getByRole('region', { name: 'Chat with Polvo' }).getByRole('button', { name: 'Log of this turn' }).last().click()
    await expect(asked().text).toBeVisible()
    await expect.poll(() => chats).toBe(1)
    again = true
    // Another turn of the space, which makes the open log load again.
    await page.evaluate(async (threadId) => {
      const { spaces } = await (await fetch('/api/v1/spaces')).json()
      await fetch(`/api/v1/spaces/${spaces[0].id}/commands`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ v: 1, command: 'send', space_id: spaces[0].id, thread_id: threadId, request_id: crypto.randomUUID(), text: 'again' }),
      })
    }, chat.split('/').at(-1)!)
    // The page shows a trace after whatever its load asked for, so the count is whole by now.
    await expect(asked().text).toHaveText('loaded again')
    expect(chats).toBe(1)
    // The new turn still loads the trace. A plain unroute would answer a held load before the handler does.
    await page.unrouteAll({ behavior: 'wait' })
  })
})
