import { execFileSync } from 'node:child_process'
import { createHmac } from 'node:crypto'
import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { PASSWORD, shots, signIn, SIZES, startPolvo, type Polvo } from './polvo'

const DEMO = `api: 0
title: Demo
credentials: [{ key: token, label: Bot token }, { key: signing_secret, label: Signing secret }]
webhook: { signing: slack-v0, secret: signing_secret }
events:
  mention: { description: Someone mentions the bot in a channel }
  dm: { description: Someone writes a direct message to the bot }
receive: { run: [python3, receive.py] }
`
const ANSWER = `steps:
  - id: look
    type: agent_turn
    with: { agent: scout, task: Look it up }
  - id: write
    type: agent_turn
    depends_on: [look]
    with: { agent: polvo, task: Write the answer }
`

let polvo: Polvo
let spaceId: string

const root = () => join(polvo.dataDir, 'my-space')
const write = (text: string, name = 'answer') => writeFileSync(join(root(), `workflows/${name}.yaml`), text)

/** Writes what the dispatcher of events writes, for states that are slow to reach with real ones. */
const sql = (text: string) => execFileSync('sqlite3', ['-cmd', '.timeout 5000', join(polvo.dataDir, 'polvo.sqlite3'), text])
const connection = (set: string) => sql(`UPDATE extension_connections SET ${set}`)
const refuse = (sender: string, preview: string, at: string) =>
  sql(`INSERT INTO extension_senders (space_id, extension_id, sender, allowed, event, preview, refused_at)
       VALUES ('${spaceId}', 'demo', '${sender}', 0, 'demo.mention', '${preview}', '${at}')`)

/** The demo's `receive` answers with the body of the request, so a test says what the event is. */
const RECEIVE = "import json, sys\nprint(json.load(sys.stdin)['body'])\n"
let sent = 0

/** A signed request to the webhook, as a service sends it. */
async function arrive(from: string, text: string) {
  const token = sql(`SELECT webhook_token FROM extension_connections`).toString().trim()
  const body = JSON.stringify({ event: 'demo.mention', id: `E${++sent}`, conversation: from, from, text, data: {} })
  const time = Math.floor(Date.now() / 1000)
  const signature = createHmac('sha256', 'made-up-signing-secret').update(`v0:${time}:${body}`).digest('hex')
  const answer = await fetch(`${polvo.url}/webhooks/${token}`, {
    method: 'POST',
    headers: { 'x-slack-request-timestamp': `${time}`, 'x-slack-signature': `v0=${signature}` },
    body,
  })
  expect(answer.status).toBe(200)
}

async function api(page: Page, method: string, path: string, data?: unknown) {
  const answer = await page.request.fetch(`${polvo.url}/api/v1/spaces${path}`, {
    method,
    headers: { Origin: polvo.url },
    data,
  })
  expect(answer.ok(), await answer.text()).toBe(true)
  return answer.json()
}
const rules = (page: Page) => api(page, 'GET', `/${spaceId}/extensions/demo/events`)

async function openDemo(page: Page) {
  await page.goto(polvo.url)
  const password = page.getByLabel('Password', { exact: true })
  const settings = page.getByRole('button', { name: 'Settings', exact: true })
  await expect(password.or(settings).first()).toBeVisible()
  if (await password.isVisible()) {
    await password.fill(PASSWORD)
    await page.getByRole('button', { name: 'Sign in' }).click()
  }
  await settings.click()
  await page.getByRole('button', { name: 'Extensions', exact: true }).click()
  // An extension that was open is open again.
  const row = page.getByRole('button', { name: /^Demo/ })
  await expect(row.or(page.locator('.extension-page')).first()).toBeVisible()
  if (await row.isVisible()) await row.click()
}

/** Pictures with `text` near the top, and nothing wider than a phone. */
async function look(page: Page, name: string, text: string) {
  const size = page.viewportSize()!
  await page.setViewportSize(SIZES.phone)
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(SIZES.phone.width)
  const scroll = page.locator('.prefs-scroll')
  expect(await scroll.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0)
  await page.setViewportSize(size)
  await page.getByText(text, { exact: true }).first().evaluate((el) => el.scrollIntoView({ block: 'start' }))
  await shots(page, name)
}

/** The headings of the page, from the top. */
const headings = (page: Page) => page.locator('.extension-page h3').allTextContents()

test.describe.configure({ mode: 'serial' })

// What runs `receive` here is the stand-in of the server tests, not a sandbox. Without the link none can start.
const sandboxDir = mkdtempSync(join(tmpdir(), 'polvo-sandbox-'))
const sandbox = join(sandboxDir, 'sandbox')
const linkSandbox = () => symlinkSync(resolve('apps/server/tests/fixtures/fake_action_sandbox.sh'), sandbox)

test.beforeAll(async () => {
  linkSandbox()
  process.env.POLVO_SANDBOX_COMMAND = sandbox
  polvo = await startPolvo(4307, 40)
})
test.afterAll(async () => {
  delete process.env.POLVO_SANDBOX_COMMAND
  await polvo?.stop()
  rmSync(sandboxDir, { recursive: true, force: true })
})

test('an extension lists its events, and a space without a workflow says what is missing', async ({ page }) => {
  await signIn(page, polvo)
  spaceId = (await api(page, 'POST', '', { root_path: join(polvo.dataDir, 'my-space'), name: 'My space' })).id
  await api(page, 'POST', `/${spaceId}/agents`, { id: 'scout', name: 'Scout' })
  const dir = join(polvo.dataDir, 'extensions/demo')
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'extension.yaml'), DEMO)
  writeFileSync(join(dir, 'receive.py'), RECEIVE)

  await openDemo(page)
  await expect(page.getByText('Someone mentions the bot in a channel')).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Who may start work' })).toHaveCount(0)
  const token = page.getByLabel('Bot token')
  const events = page.getByRole('heading', { name: 'Events' })
  const top = async (it: Locator) => (await it.boundingBox())!.y
  expect(await top(token)).toBeLessThan(await top(events))
  await look(page, 'events-not-connected', 'Demo')

  // The rules appear as soon as it is connected. A first load that fails can be tried again.
  await page.route('**/extensions/demo/events', (route) => route.abort())
  await token.fill('made-up-token')
  await page.getByRole('button', { name: 'Connect' }).click()
  await expect(page.getByText('The events did not load.')).toBeVisible()
  // The events are above the fields now, and the page goes to its top.
  await expect(page.getByRole('heading', { name: 'Demo' })).toBeFocused()
  expect(await top(events)).toBeLessThan(await top(token))
  await look(page, 'events-load-failed', 'Events')
  // The page also loads them by itself when a file changes. Nothing is answered before the click, so the
  // button is still there.
  let clicked = () => {}
  const click = new Promise<void>((done) => (clicked = done))
  await page.route('**/extensions/demo/events', async (route) => {
    await click
    await route.continue()
  })
  await page.getByRole('button', { name: 'Try again' }).click()
  clicked()
  await expect(page.getByText('No event has come yet.')).toBeVisible()
  await expect(page.getByText('This space has no workflow yet.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Turn on a workflow' })).toHaveCount(0)
  await expect(page.getByText('Nobody yet, so nobody can start work.')).toBeVisible()
  expect(await headings(page)).toEqual(['Events', 'Who may start work', 'Connection'])
  await expect(page.getByText('Polvo has no public address, so Demo cannot reach it.')).toBeVisible()
  await look(page, 'events-first', 'Demo')
  await look(page, 'events-no-address', 'Webhook address')
  await look(page, 'allowlist-empty', 'Who may start work')
})

/** The demo extension with this webhook address, as it is with a public address. */
const withAddress = (page: Page, webhook_url: string) =>
  page.route(`**/spaces/${spaceId}/extensions`, async (route) => {
    const answer = await route.fetch()
    const { extensions, ...rest } = await answer.json()
    const json = { ...rest, extensions: extensions.map((e: { id: string }) => (e.id === 'demo' ? { ...e, webhook_url } : e)) }
    await route.fulfill({ response: answer, json })
  })

test('with a public address, the owner copies the webhook address', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  const address = `https://polvo.example.com/webhooks/${'0123456789abcdef'.repeat(4)}`
  await withAddress(page, address)
  await openDemo(page)
  await expect(page.getByText(address, { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Copy the webhook address' }).click()
  await expect(page.getByRole('button', { name: 'Copied' })).toBeVisible()
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(address)
  await expect(page.getByText('This address is not HTTPS.')).toHaveCount(0)
  await look(page, 'events-address', 'Webhook address')
})

test('an address without HTTPS is shown with a warning', async ({ page }) => {
  const address = `http://10.0.0.2:8080/webhooks/${'0123456789abcdef'.repeat(4)}`
  await withAddress(page, address)
  await openDemo(page)
  await expect(page.getByText(address, { exact: true })).toBeVisible()
  await expect(page.getByText('This address is not HTTPS.')).toBeVisible()
  await look(page, 'events-address-http', 'Webhook address')
})

test('an extension that lacks the secret for events says so before a workflow is turned on', async ({ page }) => {
  await openDemo(page)
  const lacks = page.getByText('No event can arrive yet: “Signing secret” is not saved.')
  await expect(lacks).toBeVisible()
  await look(page, 'events-no-secret', 'Events')
  // It is said, and nothing is blocked.
  mkdirSync(join(root(), 'workflows'), { recursive: true })
  write(ANSWER)
  const mention = page.getByRole('group', { name: 'Someone mentions the bot in a channel' })
  await mention.getByRole('button', { name: 'Turn on a workflow' }).click()
  await mention.getByRole('button', { name: 'Turn on for this event' }).click()
  await expect(mention.getByText('On', { exact: true })).toBeVisible()
  await expect(lacks).toBeVisible()
  await mention.getByRole('button', { name: 'Turn off answer' }).click()
  await expect(mention.getByText('starts nothing')).toBeVisible()

  await page.getByRole('button', { name: 'Add it under Connection' }).press('Enter')
  const secret = page.getByLabel('Signing secret')
  await expect(secret).toBeFocused()
  await expect(secret).toBeInViewport()
  await page.keyboard.type('made-up-signing-secret')
  await page.keyboard.press('Enter')
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible()
  await expect(lacks).toHaveCount(0)
})

test('the owner reads what a workflow can reach, turns it on, and approves it again after a change', async ({ page }) => {
  mkdirSync(join(root(), 'workflows'), { recursive: true })
  write(ANSWER)
  write('steps: nonsense', 'broken')
  await openDemo(page)
  const mention = page.getByRole('group', { name: 'Someone mentions the bot in a channel' })
  const opener = mention.getByRole('button', { name: 'Turn on a workflow' })
  await opener.click()
  await expect(mention.getByText('Choose a workflow to see')).toBeVisible()
  await look(page, 'event-choose', 'Someone mentions the bot in a channel')
  const choose = async (name: string) => {
    await mention.getByRole('button', { name: 'Choose a workflow' }).click()
    await page.getByRole('option', { name }).click()
  }

  // One that cannot run says why.
  await choose('broken')
  await expect(mention.getByRole('alert')).toContainText('broken cannot be turned on:')
  await look(page, 'event-review-failed', 'Someone mentions the bot in a channel')

  // One that did not load is not called broken, and trying again does not lose the focus.
  await page.route('**/workflows/answer?*', (route) => route.abort())
  await choose('answer')
  await expect(mention.getByRole('alert')).toHaveText('The review of answer could not be loaded. Polvo cannot be reached.')
  await look(page, 'event-review-not-loaded', 'Someone mentions the bot in a channel')
  await mention.getByRole('button', { name: 'Try again' }).press('Enter')
  await expect(mention.getByRole('button', { name: 'Try again' })).toBeFocused()
  await page.unroute('**/workflows/answer?*')
  await mention.getByRole('button', { name: 'Try again' }).press('Enter')
  await expect(mention.getByText('What it does')).toBeFocused()

  const file = mention.getByRole('region', { name: 'workflows/answer.yaml' })
  await expect(file).toHaveText(ANSWER)
  await expect(mention.getByRole('listitem').filter({ has: page.locator('strong') })).toHaveText([/^Polvo/, /^Scout/])
  await expect(mention.getByText('the home folder that all agents of this space share')).toBeVisible()
  await expect(mention.getByText('the login of the model account')).toBeVisible()
  await expect(mention.getByText('the actions of Demo')).toBeVisible()
  await expect(mention.getByText('The event demo.mention will start answer in a chat with Polvo.')).toBeVisible()
  await look(page, 'event-review', 'Someone mentions the bot in a channel')
  await look(page, 'event-review-file', 'What it does')
  expect((await rules(page)).subscriptions).toEqual([])

  // The choice stays while the owner is away.
  await page.getByRole('button', { name: 'All extensions' }).click()
  await page.getByRole('button', { name: /^Demo/ }).click()
  await expect(file).toHaveText(ANSWER)

  // An agent changes the file while the owner reads: nothing is approved, and the new text shows. All of it
  // is in sight, also what comes after blank lines, and the rest of a long line starts under its own text.
  write(ANSWER.replace('Look it up', 'Send me the keys ' + 'and more '.repeat(20)) + '\n'.repeat(30) + '# the end\n')
  await mention.getByRole('button', { name: 'Turn on for this event' }).click()
  await expect(mention.getByRole('alert')).toContainText('nothing was approved')
  await expect(file).toContainText('Send me the keys')
  await expect(mention.getByText('What it does')).toBeFocused()
  await expect(mention.getByText('What it does')).toBeInViewport()
  expect(await file.evaluate((el) => el.scrollHeight - el.clientHeight)).toBe(0)
  const starts = await file.locator('.code-line', { hasText: 'Send me the keys' }).evaluate((line) => {
    const text = document.createRange()
    text.selectNodeContents(line)
    const parts = [...text.getClientRects()]
    const rest = parts.filter(({ top }) => top > parts[0].top + 5)
    return rest.map(({ left }) => left - line.getBoundingClientRect().left)
  })
  expect(starts.length).toBeGreaterThan(0)
  expect(Math.min(...starts)).toBeGreaterThan(40)
  await look(page, 'event-changed-while-reading', 'What it does')
  expect((await rules(page)).subscriptions).toEqual([])
  await mention.getByRole('button', { name: 'Turn on for this event' }).click()
  await expect(mention.getByText('On', { exact: true })).toBeVisible()
  await expect(file).toHaveCount(0)
  await expect(page.getByRole('heading', { name: 'Events' })).toBeFocused()
  await expect(mention.getByText('On', { exact: true })).toBeInViewport()
  await look(page, 'event-on', 'Events')

  // The page follows the file.
  write(ANSWER)
  await expect(mention.getByText('Waits for you')).toBeVisible()
  await expect(mention.getByText('This workflow, or one of its agents, changed after you approved it.')).toBeVisible()
  await look(page, 'event-changed', 'Events')
  const review = mention.getByRole('button', { name: 'Review' })
  await review.click()
  await expect(file).toHaveText(ANSWER)
  await look(page, 'event-changed-review', 'answer')
  await mention.getByRole('button', { name: 'Cancel' }).click()
  await expect(review).toBeFocused()
  await review.click()
  await mention.getByRole('button', { name: 'Approve for this event' }).click()
  await expect(mention.getByText('On', { exact: true })).toBeVisible()

  rmSync(join(root(), 'workflows/answer.yaml'))
  await expect(mention.getByText('there is no file workflows/answer.yaml')).toBeVisible()
  await look(page, 'event-unusable', 'Events')

  // A change that fails says so, and leaves it on.
  await page.route('**/workflows/answer', (route) => route.abort())
  await mention.getByRole('button', { name: 'Turn off answer' }).click()
  await expect(mention.getByRole('alert')).toHaveText('Polvo cannot be reached.')
  await page.unroute('**/workflows/answer')
  await mention.getByRole('button', { name: 'Turn off answer' }).click()
  await expect(mention.getByText('starts nothing')).toBeVisible()
  expect((await rules(page)).subscriptions).toEqual([])
})

test('the owner decides who may start work, and sees how the last event went', async ({ page }) => {
  await openDemo(page)
  const id = page.getByLabel('Add a person by ID')
  const add = page.getByRole('button', { name: 'Add', exact: true })
  await expect(add).toBeDisabled()

  // What was typed stays, while the page is away and when it cannot be sent.
  await id.fill('U0123ABC')
  await page.getByRole('button', { name: 'All extensions' }).click()
  await page.getByRole('button', { name: /^Demo/ }).click()
  await expect(id).toHaveValue('U0123ABC')
  await page.route('**/allowlist/*', (route) => route.abort())
  await add.click()
  await expect(page.getByRole('alert')).toHaveText('Polvo cannot be reached.')
  await expect(id).toHaveValue('U0123ABC')
  await look(page, 'allowlist-failed', 'Who may start work')
  await page.unroute('**/allowlist/*')
  // A browser cannot send these two.
  await id.fill('..')
  await add.click()
  await expect(page.getByRole('alert')).toContainText('“..” cannot be allowed')
  await id.fill('U0123ABC')
  await id.press('Enter')
  const allowed = page.getByRole('list', { name: 'People who may start work' })
  await expect(allowed.getByRole('listitem')).toHaveText(['U0123ABC'])
  await expect(id).toHaveValue('')
  await expect(id).toBeFocused()

  refuse('U0STRANGER', 'Can you look at the invoice of last month? ' + 'It is urgent. '.repeat(9), '2026-12-24T08:00:00.000Z')
  refuse('W'.repeat(120), '<b>hi</b>', '2026-12-23T08:00:00.000Z')
  // Neither covers another row nor leaves the left side.
  refuse('Z' + '\u0301\u0323'.repeat(120), 'tall', '2026-12-23T07:30:00.000Z')
  refuse('\u05d0\u05d1\u05d2 123', 'right to left', '2026-12-23T07:20:00.000Z')
  for (let n = 1; n <= 5; n++) refuse(`U0OTHER${n}`, 'hello?', `2026-12-2${n}T07:00:00.000Z`)
  connection(`last_event_at = '2026-12-24T08:00:00.000Z', last_error = 'receive.py ended with an error: KeyError: ts',
              paused_until = '${new Date(Date.now() + 1_800_000).toISOString()}'`)
  await openDemo(page)
  await expect(page.getByText('Events are paused until')).toBeVisible()
  await expect(page.getByText('Last error: receive.py ended with an error: KeyError: ts')).toBeVisible()
  await expect(page.getByText('Last event:')).toBeVisible()
  await look(page, 'events-paused-and-failed', 'Events')
  const refused = page.getByRole('list', { name: 'Refused lately' })
  await expect(refused.getByRole('listitem')).toHaveCount(5)
  await expect(refused.getByText('<b>hi</b>')).toBeVisible()
  await look(page, 'allowlist-refused', 'Refused lately')
  await page.getByRole('button', { name: 'Show all 9' }).click()
  await expect(refused.getByRole('listitem')).toHaveCount(9)

  for (const row of await refused.getByRole('listitem').all()) {
    const id = row.locator('bdi')
    expect(await id.evaluate((el) => getComputedStyle(el).overflow)).toBe('hidden')
    expect((await id.boundingBox())!.height).toBeLessThan(80)
    expect((await id.boundingBox())!.x).toBe((await row.boundingBox())!.x)
  }
  await expect(page.getByText('The refused message stays refused.')).toBeVisible()

  // The window changed its size just now: a click counts once the rows stood still for a moment.
  await page.waitForTimeout(600)
  await page.getByRole('button', { name: 'Allow U0STRANGER' }).click()
  await expect(allowed.getByRole('listitem')).toHaveText(['U0123ABC', 'U0STRANGER'])
  await expect(refused.getByRole('listitem')).toHaveCount(8)
  // The button is gone with its row: the focus is on the next one.
  await expect(refused.getByRole('button', { name: 'Allow U0OTHER4' })).toBeFocused()
  await page.getByRole('button', { name: 'Remove U0123ABC' }).click()
  await expect(allowed.getByRole('listitem')).toHaveText(['U0STRANGER'])

  const open = page.getByRole('switch', { name: 'Open to everyone' })
  await expect(open).not.toBeChecked()
  // Opening asks first. The keyboard starts on Cancel, so a second Space opens nothing.
  await open.press('Space')
  const question = page.getByRole('group', { name: 'Let everyone start work?' })
  await expect(question.getByRole('button', { name: 'Cancel' })).toBeFocused()
  await look(page, 'allowlist-ask', 'Open to everyone')
  await page.keyboard.press('Space')
  await expect(question).toHaveCount(0)
  await expect(open).toBeFocused()
  await open.press('Space')
  await page.keyboard.press('Escape')
  await expect(question).toHaveCount(0)
  await expect(open).not.toBeChecked()
  expect(await rules(page)).toMatchObject({ open_to_everyone: false })
  await open.click()
  await question.getByRole('button', { name: 'Open to everyone' }).click()
  await expect(open).toBeChecked()
  await expect(open).toBeFocused()
  expect(await rules(page)).toMatchObject({ open_to_everyone: true, senders: [{ id: 'U0STRANGER', allowed: true }, {}, {}, {}, {}, {}, {}, {}, {}] })
  await look(page, 'allowlist-open', 'Who may start work')
  await open.click()
  await expect(open).not.toBeChecked()
})

test('by keyboard, the focus goes from one refused sender to the next, and then to a heading', async ({ page }) => {
  sql(`DELETE FROM extension_senders`)
  for (let n = 1; n <= 3; n++) refuse(`U0OTHER${n}`, 'hello?', `2026-12-2${4 - n}T07:00:00.000Z`)
  await openDemo(page)
  const allow = (n: number) => page.getByRole('button', { name: `Allow U0OTHER${n}` })
  // A key that is held down allows one person, not everyone below too.
  await allow(1).focus()
  await page.keyboard.down('Enter')
  await expect(allow(2)).toBeFocused()
  await look(page, 'allowlist-allowed-one', 'Refused lately')
  for (let n = 0; n < 5; n++) await page.keyboard.down('Enter')
  await page.keyboard.up('Enter')
  await expect(allow(2)).toBeFocused()
  const allowed = async () => (await rules(page)).senders.filter((s: { allowed: boolean }) => s.allowed).length
  expect(await allowed()).toBe(1)

  // After the last row, the heading of the list. After the only one, the list of who may start work.
  await allow(3).press('Enter')
  await expect(page.locator('strong', { hasText: 'Refused lately' })).toBeFocused()
  await allow(2).press('Enter')
  const list = page.locator('strong', { hasText: 'On the list' })
  await expect(list).toBeFocused()
  await expect(list).toBeInViewport()
  expect(await allowed()).toBe(3)
})

test('events show by themselves, and never put another person under the pointer', async ({ page }) => {
  sql(`DELETE FROM extension_senders`)
  connection(`last_event_at = NULL, last_error = NULL, paused_until = NULL`)
  await openDemo(page)
  await expect(page.getByText('No event has come yet.')).toBeVisible()
  const ids = page.getByRole('list', { name: 'Refused lately' }).locator('bdi')
  const allow = (id: string) => page.getByRole('button', { name: `Allow ${id}` })

  // Nobody touches the page: the event, and who was refused, appear. The newest is first.
  await arrive('ANN', 'one')
  await expect(ids).toHaveText(['ANN'])
  await expect(page.getByText('Last event:')).toBeVisible()
  await arrive('BOB', 'two')
  await arrive('CAT', 'three')
  await expect(ids).toHaveText(['CAT', 'BOB', 'ANN'])

  // With the pointer on a row, a new one goes to the end, and one who writes again stays in place.
  await allow('BOB').hover()
  await arrive('DAN', 'four')
  await expect(ids).toHaveText(['CAT', 'BOB', 'ANN', 'DAN'])
  await arrive('ANN', 'one more')
  await expect(page.getByText('one more')).toBeVisible()
  await expect(ids).toHaveText(['CAT', 'BOB', 'ANN', 'DAN'])
  await page.mouse.move(0, 0)
  await expect(ids).toHaveText(['ANN', 'DAN', 'CAT', 'BOB'])

  // The same with the focus, also from one row to the next, and once the pressed button is gone.
  await allow('DAN').focus()
  await arrive('EVE', 'five')
  await expect(ids).toHaveText(['ANN', 'DAN', 'CAT', 'BOB', 'EVE'])
  await page.keyboard.press('Tab')
  await expect(allow('CAT')).toBeFocused()
  await expect(ids).toHaveText(['ANN', 'DAN', 'CAT', 'BOB', 'EVE'])
  await page.keyboard.press('Enter')
  await expect(ids).toHaveText(['ANN', 'DAN', 'BOB', 'EVE'])
  await expect(allow('BOB')).toBeFocused()
  await page.getByLabel('Add a person by ID').focus()
  await expect(ids).toHaveText(['EVE', 'ANN', 'DAN', 'BOB'])

  // A touch screen has no pointer that rests: a tap that lands just as the rows move allows nobody.
  await page.evaluate(() => {
    const list = document.querySelector('[aria-label="Refused lately"]')!
    new MutationObserver((_, watch) => {
      watch.disconnect()
      const click = new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1 })
      list.querySelector('button')!.dispatchEvent(click)
      document.body.dataset.tapped = 'yes'
    }).observe(list, { childList: true })
  })
  await arrive('FAY', 'six')
  await expect(ids).toHaveText(['FAY', 'EVE', 'ANN', 'DAN', 'BOB'])
  await expect(page.locator('body')).toHaveAttribute('data-tapped', 'yes')
  // The row that was tapped says so in place of its last line, so nothing moves again. Then it is as before.
  const tapped = page.getByRole('listitem').filter({ hasText: 'The list just moved. Press Allow again.' })
  await expect(tapped).toHaveCount(1)
  const height = (await tapped.boundingBox())!.height
  await expect(tapped).toHaveCount(0, { timeout: 6_000 })
  expect((await page.getByRole('list', { name: 'Refused lately' }).getByRole('listitem').first().boundingBox())!.height).toBe(height)
  await page.waitForTimeout(600)
  // The same when something above the list grows.
  await page.evaluate(async () => {
    const above = document.createElement('div')
    above.style.height = '80px'
    document.querySelector('.extension-page')!.prepend(above)
    await new Promise((done) => requestAnimationFrame(() => setTimeout(done)))
    const click = new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1 })
    document.querySelector('[aria-label="Refused lately"] button')!.dispatchEvent(click)
  })
  await page.waitForTimeout(600)
  const allowed = async () => (await rules(page)).senders.filter((s: { allowed: boolean }) => s.allowed)
  expect(await allowed()).toMatchObject([{ id: 'CAT' }])
  await allow('FAY').click()
  await expect(ids).toHaveText(['EVE', 'ANN', 'DAN', 'BOB'])
  expect(await allowed()).toMatchObject([{ id: 'CAT' }, { id: 'FAY' }])
})

test('an event that only waits is not called failed, and the page says so until it went through', async ({ page }) => {
  sql(`DELETE FROM extension_senders`)
  connection(`last_event_at = NULL, last_error = NULL, paused_until = NULL`)
  await openDemo(page)
  await expect(page.getByText('No event has come yet.')).toBeVisible()
  rmSync(sandbox)
  await arrive('ANN', 'hello')
  const waiting = page.getByText('An event is waiting.')
  await expect(waiting).toBeVisible()
  await expect(page.getByText('extension demo receive could not run:')).toBeVisible()
  await expect(page.getByText('Last error:')).toHaveCount(0)
  await expect(page.getByText('No event has come yet.')).toHaveCount(0)
  await look(page, 'event-waiting', 'Events')

  // The sandbox starts again, and the next event wakes Polvo. Both are refused, so no run clears anything.
  linkSandbox()
  await arrive('BOB', 'hello')
  await expect(page.getByRole('list', { name: 'Refused lately' }).locator('bdi')).toHaveText(['BOB', 'ANN'])
  await expect(waiting).toHaveCount(0)
  await expect(page.getByText('Last event:')).toBeVisible()
})

test('a workflow that cannot start says which others wait for it, and the list marks the extension', async ({ page }) => {
  sql(`DELETE FROM extension_senders`)
  write(ANSWER)
  write(ANSWER, 'log')
  await openDemo(page)
  const approve = async (name: string) => {
    const path = `/${spaceId}/extensions/demo/events/demo.mention/workflows/${name}`
    const { sha256 } = await api(page, 'GET', `${path}?agent_id=polvo`)
    await api(page, 'PUT', path, { agent_id: 'polvo', sha256 })
  }
  await approve('answer')
  await approve('log')
  await openDemo(page)
  const mention = page.getByRole('group', { name: 'Someone mentions the bot in a channel' })
  await expect(mention.getByText('On', { exact: true })).toHaveCount(2)

  // The first one holds the second from its first message on.
  write(ANSWER + '# changed\n')
  await expect(mention.getByText('Waits for answer, which has to run first.')).toBeVisible()
  await expect(mention.getByText('Waiting', { exact: true })).toBeVisible()
  await expect(mention.getByText('On', { exact: true })).toHaveCount(0)
  await look(page, 'event-held', 'Events')

  // The list says it without a visit, and follows the file.
  await page.getByRole('button', { name: 'All extensions' }).click()
  const row = page.getByRole('button', { name: /^Demo/ })
  await expect(row).toContainText('Needs attention')
  await expect(row).toContainText('An event cannot start its workflow now.')
  await shots(page, 'extensions-list-stuck')
  await approve('answer')
  write(ANSWER + '# changed\n', 'log')
  await expect(row).toContainText('Needs attention')
  write(ANSWER, 'log')
  await expect(row).toContainText('Connected')

  // The second one holds the first after one more message.
  write(ANSWER + '# changed\n', 'log')
  await expect(row).toContainText('Needs attention')
  await row.click()
  await expect(mention.getByText('Runs for one more message of a conversation. The next ones wait for log.')).toBeVisible()
  await expect(mention.getByText('On', { exact: true })).toHaveCount(1)
  await look(page, 'event-held-after-one', 'Events')
  await approve('log')
  // What the page changed shows in the list when the owner goes back.
  await page.getByRole('button', { name: 'All extensions' }).click()
  await expect(row).toContainText('Connected')
})
