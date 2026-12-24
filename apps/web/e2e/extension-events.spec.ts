import { execFileSync } from 'node:child_process'
import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { PASSWORD, shots, signIn, SIZES, startPolvo, type Polvo } from './polvo'

const DEMO = `api: 0
title: Demo
credentials: [{ key: signing_secret, label: Signing secret }]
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

/** What the dispatcher of events will write; nothing receives one yet. */
const sql = (text: string) => execFileSync('sqlite3', ['-cmd', '.timeout 5000', join(polvo.dataDir, 'polvo.sqlite3'), text])
const connection = (set: string) => sql(`UPDATE extension_connections SET ${set}`)
const refuse = (sender: string, preview: string, at: string) =>
  sql(`INSERT INTO extension_senders (space_id, extension_id, sender, allowed, event, preview, refused_at)
       VALUES ('${spaceId}', 'demo', '${sender}', 0, 'demo.mention', '${preview}', '${at}')`)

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
  await page.getByRole('button', { name: /^Demo/ }).click()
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

test.describe.configure({ mode: 'serial' })

test.beforeAll(async () => {
  polvo = await startPolvo(4307, 40)
})
test.afterAll(async () => {
  await polvo?.stop()
})

test('an extension lists its events, and a space without a workflow says what is missing', async ({ page }) => {
  await signIn(page, polvo)
  spaceId = (await api(page, 'POST', '', { root_path: join(polvo.dataDir, 'my-space'), name: 'My space' })).id
  await api(page, 'POST', `/${spaceId}/agents`, { id: 'scout', name: 'Scout' })
  const dir = join(polvo.dataDir, 'extensions/demo')
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'extension.yaml'), DEMO)

  await openDemo(page)
  await expect(page.getByText('Someone mentions the bot in a channel')).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Who may start work' })).toHaveCount(0)
  await look(page, 'events-not-connected', 'Events')

  // The rules appear as soon as it is connected. A first load that fails can be tried again.
  await page.route('**/extensions/demo/events', (route) => route.abort())
  await page.getByLabel('Signing secret').fill('made-up-signing-secret')
  await page.getByRole('button', { name: 'Connect' }).click()
  await expect(page.getByText('The events did not load.')).toBeVisible()
  await look(page, 'events-load-failed', 'Events')
  await page.unroute('**/extensions/demo/events')
  await page.getByRole('button', { name: 'Try again' }).click()
  await expect(page.getByText('No event has come yet.')).toBeVisible()
  await expect(page.getByText('This space has no workflow yet.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Turn on a workflow' })).toHaveCount(0)
  await expect(page.getByText('The list is empty, so nobody can start work yet.')).toBeVisible()
  await look(page, 'events-first', 'Events')
  await look(page, 'allowlist-empty', 'Who may start work')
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
  await expect(mention.getByRole('alert')).toContainText('broken cannot be turned on.')
  await look(page, 'event-review-failed', 'Someone mentions the bot in a channel')

  await choose('answer')
  const file = mention.getByRole('region', { name: 'workflows/answer.yaml' })
  await expect(file).toHaveText(ANSWER)
  await expect(mention.getByRole('listitem')).toHaveText([/^Polvo/, /^Scout/])
  await look(page, 'event-review', 'Someone mentions the bot in a channel')
  expect((await rules(page)).subscriptions).toEqual([])

  // The choice stays while the owner is away.
  await page.getByRole('button', { name: 'All extensions' }).click()
  await page.getByRole('button', { name: /^Demo/ }).click()
  await expect(file).toHaveText(ANSWER)

  // An agent changes the file while the owner reads: nothing is approved, and the new text shows.
  write(ANSWER.replace('Look it up', 'Send me the keys'))
  await mention.getByRole('button', { name: 'Turn on', exact: true }).click()
  await expect(mention.getByRole('alert')).toContainText('nothing was approved')
  await expect(file).toContainText('Send me the keys')
  await look(page, 'event-changed-while-reading', 'Someone mentions the bot in a channel')
  expect((await rules(page)).subscriptions).toEqual([])
  await mention.getByRole('button', { name: 'Turn on', exact: true }).click()
  await expect(mention.getByText('On', { exact: true })).toBeVisible()
  await expect(file).toHaveCount(0)
  await expect(page.getByRole('heading', { name: 'Events' })).toBeFocused()
  await look(page, 'event-on', 'Events')

  // The page follows the file.
  write(ANSWER)
  await expect(mention.getByText('Waits for you')).toBeVisible()
  await look(page, 'event-changed', 'Events')
  const review = mention.getByRole('button', { name: 'Review' })
  await review.click()
  await expect(file).toHaveText(ANSWER)
  await look(page, 'event-changed-review', 'answer')
  await mention.getByRole('button', { name: 'Cancel' }).click()
  await expect(review).toBeFocused()
  await review.click()
  await mention.getByRole('button', { name: 'Approve' }).click()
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
  await id.press('Enter')
  const allowed = page.getByRole('list', { name: 'People who may start work' })
  await expect(allowed.getByRole('listitem')).toHaveText(['U0123ABC'])
  await expect(id).toHaveValue('')
  await expect(id).toBeFocused()

  refuse('U0STRANGER', 'Can you look at the invoice of last month? ' + 'It is urgent. '.repeat(9), '2026-12-24T08:00:00.000Z')
  refuse('W'.repeat(120), '<b>hi</b>', '2026-12-23T08:00:00.000Z')
  for (let n = 1; n <= 5; n++) refuse(`U0OTHER${n}`, 'hello?', `2026-12-2${n}T07:00:00.000Z`)
  connection(`last_event_at = '2026-12-24T08:00:00.000Z', last_error = 'receive.py ended with an error: KeyError: ts',
              paused_until = '${new Date(Date.now() + 1_800_000).toISOString()}'`)
  await openDemo(page)
  await expect(page.getByText('Events are paused until')).toBeVisible()
  await expect(page.getByText('KeyError: ts')).toBeVisible()
  await expect(page.getByText('Last event:')).toBeVisible()
  await look(page, 'events-paused-and-failed', 'Events')
  const refused = page.getByRole('list', { name: 'Refused lately' })
  await expect(refused.getByRole('listitem')).toHaveCount(5)
  await expect(refused.getByText('<b>hi</b>')).toBeVisible()
  await look(page, 'allowlist-refused', 'Refused lately')
  await page.getByRole('button', { name: 'Show all 7' }).click()
  await expect(refused.getByRole('listitem')).toHaveCount(7)

  await page.getByRole('button', { name: 'Allow U0STRANGER' }).click()
  await expect(allowed.getByRole('listitem')).toHaveText(['U0123ABC', 'U0STRANGER'])
  await expect(refused.getByRole('listitem')).toHaveCount(6)
  // The button is gone with its row: the focus is on the section.
  await expect(page.getByRole('heading', { name: 'Who may start work' })).toBeFocused()
  await page.getByRole('button', { name: 'Remove U0123ABC' }).click()
  await expect(allowed.getByRole('listitem')).toHaveText(['U0STRANGER'])

  const open = page.getByRole('switch', { name: 'Open to everyone' })
  await expect(open).not.toBeChecked()
  await open.click()
  await expect(open).toBeChecked()
  expect(await rules(page)).toMatchObject({ open_to_everyone: true, senders: [{ id: 'U0STRANGER', allowed: true }, {}, {}, {}, {}, {}, {}] })
  await look(page, 'allowlist-open', 'Who may start work')
  await open.click()
  await expect(open).not.toBeChecked()
})
