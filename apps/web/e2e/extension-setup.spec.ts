import { createHmac } from 'node:crypto'
import { createServer } from 'node:http'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { PASSWORD, shots, signIn, SIZES, startPolvo, type Polvo } from './polvo'

const DEMO = `api: 0
title: Demo
credentials:
  - { key: token, label: Bot token, prefix: demo-, help: "Demo calls it **Bot User Token**." }
  - { key: signing_secret, label: Signing secret }
webhook: { signing: slack-v0, secret: signing_secret }
events:
  mention: { description: Someone mentions the bot }
  dm: { description: Someone writes to the bot }
receive: { run: [python3, receive.py] }
setup:
  connect:
    - title: Make the app
      text: Demo opens with the form filled in. Come back with its **Signing Secret**.
      text_without_address: Demo opens with the form filled in. It can only post.
      link:
        label: Create the app
        url: https://demo.example.com/apps?new=1
        parameter: manifest
        file: app.yaml
        file_without_address: app-posts.yaml
      fields: [signing_secret]
      help: { title: The form is empty, text: Paste this text there. }
    - title: Let Demo check the address
      text: Press **Verify** in Demo.
      address_check: true
      help: { text: Demo has exactly the address above. }
    - title: Install the app
      text: Then copy the token.
      fields: [token]
  answer: { workflow: answer-in-demo, events: [dm, mention] }
  try:
    - { title: Say hello, event: dm, until: sender_allowed, text: Write to the bot., copy: [hello] }
    - { title: Ask it something, event: dm, until: answered, text: Write once more., copy: ["What can you do?"] }
    - { title: Try it in a channel, event: mention, until: answered, text: Mention the bot., copy: ["@Polvo hi"] }
`
const ANSWER = `steps:
  - id: answer
    type: agent_turn
    with: { chat: origin, task: Answer this message }
`
/** The demo's `receive` answers with the body of the request, so a test says what the event is. */
const RECEIVE = "import json, sys\nprint(json.load(sys.stdin)['body'])\n"
const SECRET = 'made-up-signing-secret'
const TOKEN = 'demo-made-up-token'

let polvo: Polvo
let spaceId: string
let sent = 0

const sandboxDir = mkdtempSync(join(tmpdir(), 'polvo-sandbox-'))
const sandbox = join(sandboxDir, 'sandbox')

/** Starts Polvo with a space, the demo extension and a model that a made-up key brings. */
async function start(page: Page, port: number, ...args: string[]) {
  polvo = await startPolvo(port, 40, ...args)
  const dir = join(polvo.dataDir, 'extensions/demo')
  mkdirSync(join(dir, 'workflows'), { recursive: true })
  writeFileSync(join(dir, 'extension.yaml'), DEMO)
  writeFileSync(join(dir, 'app.yaml'), 'address: {{webhook_address}}\n')
  writeFileSync(join(dir, 'app-posts.yaml'), 'posts: true\n')
  writeFileSync(join(dir, 'receive.py'), RECEIVE)
  writeFileSync(join(dir, 'workflows/answer-in-demo.yaml'), ANSWER)
  await signIn(page, polvo)
  await api(page, 'POST', '/credentials/providers', { provider: 'openrouter', alias: 'router', secret: 'made-up' })
  const space = await api(page, 'POST', '/spaces', { root_path: join(polvo.home, 'my-space'), name: 'My space' })
  spaceId = space.id
}

async function api(page: Page, method: string, path: string, data?: unknown) {
  const answer = await page.request.fetch(`${polvo.url}/api/v1${path}`, { method, headers: { Origin: polvo.url }, data })
  expect(answer.ok(), await answer.text()).toBe(true)
  return answer.json()
}

/** The demo extension as the API gives it. */
async function demo(page: Page) {
  const { extensions } = await api(page, 'GET', `/spaces/${spaceId}/extensions`)
  return extensions.find((one: { id: string }) => one.id === 'demo')
}

/** Sends a request to the webhook address, signed as the service does it. */
async function send(page: Page, message: object, secret = SECRET) {
  const { pathname } = new URL((await demo(page)).webhook_url)
  const body = JSON.stringify(message)
  const time = Math.floor(Date.now() / 1000)
  const signature = createHmac('sha256', secret).update(`v0:${time}:${body}`).digest('hex')
  const answer = await fetch(polvo.url + pathname, {
    method: 'POST',
    headers: { 'x-slack-request-timestamp': `${time}`, 'x-slack-signature': `v0=${signature}` },
    body,
  })
  return answer.status
}
const check = (page: Page, secret?: string) => send(page, { type: 'url_verification', challenge: 'x' }, secret)
const arrive = async (page: Page, event: string, from: string, text: string) =>
  expect(await send(page, { event: `demo.${event}`, id: `E${++sent}`, conversation: from, from, text, data: {} })).toBe(200)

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
  // Without its folder it goes by its id.
  await page.getByRole('button', { name: /^demo/i }).click()
}

/** Pastes as the browser does: the page saves it without another click. */
async function paste(page: Page, label: string, text: string) {
  await page.getByLabel(label).focus()
  await page.getByLabel(label).evaluate((field, value) => {
    const clipboardData = new DataTransfer()
    clipboardData.setData('text', value)
    field.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }))
  }, text)
}

/** Pictures, and nothing wider than a phone. */
async function look(page: Page, name: string) {
  const size = page.viewportSize()!
  await page.setViewportSize(SIZES.phone)
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(SIZES.phone.width)
  const scroll = page.locator('.prefs-scroll')
  expect(await scroll.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0)
  await page.setViewportSize(size)
  await shots(page, name)
}

/** The part or the step that is to do now. */
const now = (page: Page) => page.locator('.setup-parts [aria-current="step"]')
const title = (page: Page, name: string) => page.getByRole('heading', { name, exact: true, level: 2 })

test.beforeAll(() => {
  symlinkSync(resolve('apps/server/tests/fixtures/fake_action_sandbox.sh'), sandbox)
  process.env.POLVO_SANDBOX_COMMAND = sandbox
})
test.afterEach(async () => {
  await polvo?.stop()
})
test.afterAll(() => {
  delete process.env.POLVO_SANDBOX_COMMAND
  rmSync(sandboxDir, { recursive: true, force: true })
})

test('from not connected to a bot that answers', async ({ page }) => {
  test.setTimeout(90_000)
  await start(page, 4321, '--public-url', 'https://polvo.example.com')
  await openDemo(page)

  // The address is there before the first part, because the link holds it.
  await expect(title(page, 'Connect Demo')).toBeFocused()
  await expect(now(page).getByRole('heading')).toHaveText('Make the app')
  const link = page.getByRole('link', { name: 'Create the app' })
  const address = (await demo(page)).webhook_url as string
  expect(new URL((await link.getAttribute('href'))!).searchParams.get('manifest')).toBe(`address: ${address}\n`)
  await expect(link).toHaveAttribute('rel', /noopener/)
  await expect(page.getByText('Opens demo.example.com in a new tab.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Continue' })).toBeDisabled()
  await look(page, 'setup-connect')
  await page.getByText('The form is empty').click()
  await expect(page.getByText(`address: ${address}`)).toBeVisible()

  // The token in the wrong field is saved as the token, and the page says so.
  await paste(page, 'Signing secret', TOKEN)
  await expect(page.getByText('That was the Bot token. Polvo saved it as the Bot token.')).toBeVisible()
  await expect(page.getByLabel('Signing secret')).toHaveValue('')
  await look(page, 'setup-other-field')

  // A save that fails keeps the value, and trying again saves it.
  await page.route('**/extensions/demo/setup', (route) => route.abort())
  await paste(page, 'Signing secret', 'not-the-secret')
  await expect(page.getByText('Polvo did not save the Signing secret.')).toBeVisible()
  await expect(page.getByLabel('Signing secret')).toHaveValue('not-the-secret')
  await look(page, 'setup-save-failed')
  await page.unroute('**/extensions/demo/setup')
  await page.getByRole('button', { name: 'Try again' }).click()
  await expect(now(page).getByRole('heading')).toHaveText('Let Demo check the address')

  // Going away and coming back, also after a reload, goes on at the same part.
  await page.getByRole('button', { name: 'Finish later' }).click()
  const row = page.getByRole('button', { name: /^Demo/ })
  await expect(row).toContainText('Setup not finished')
  await expect(row).toContainText('Next: Let Demo check the address')
  await expect(row).toBeFocused()
  await look(page, 'setup-left')
  await openDemo(page)
  await expect(now(page).getByRole('heading')).toHaveText('Let Demo check the address')

  // Demo asks, and the saved secret is another one: the page says it at once.
  expect(await check(page)).not.toBe(200)
  await expect(page.getByText('Demo asked, but the Signing secret does not match.')).toBeVisible()
  await look(page, 'setup-wrong-secret')
  await page.getByRole('button', { name: 'Give it again' }).click()
  await expect(page.getByLabel('Signing secret')).toBeFocused()
  await paste(page, 'Signing secret', SECRET)
  await expect(page.getByText('Waiting for Demo’s check…')).toBeVisible()
  await expect(page.getByText('does not match.')).toHaveCount(0)
  await look(page, 'setup-waiting')
  expect(await check(page)).toBe(200)
  await expect(now(page)).toHaveCount(0)
  expect(await demo(page)).toMatchObject({ state: 'in_setup' })
  await look(page, 'setup-connect-done')
  await page.getByRole('button', { name: 'Continue' }).click()

  // The owner reads what a message can reach, and approves the file of the extension.
  await expect(title(page, 'Who answers in Demo?')).toBeFocused()
  expect(await demo(page)).toMatchObject({ state: 'connected' })
  await expect(page.getByText('No projects and no credentials')).toBeVisible()
  await look(page, 'setup-who-answers')
  await page.getByText('Read the exact file that you approve').click()
  await expect(page.getByRole('region', { name: 'workflows/answer-in-demo.yaml' })).toContainText('Answer this message')
  await page.getByRole('button', { name: 'Let Polvo answer' }).click()
  await expect(title(page, 'Try it in Demo')).toBeFocused()
  const rules = await api(page, 'GET', `/spaces/${spaceId}/extensions/demo/events`)
  expect(rules.subscriptions).toMatchObject([
    { workflow: 'answer-in-demo', state: 'approved' },
    { workflow: 'answer-in-demo', state: 'approved' },
  ])

  // The first message only shows who the owner is.
  await expect(page.getByText('Waiting for your message…')).toBeVisible()
  await look(page, 'setup-try')
  await arrive(page, 'dm', 'ANN', 'hello from Ann')
  await expect(page.getByText('Someone wrote. Is this you?')).toBeVisible()
  await expect(page.getByText('hello from Ann')).toBeVisible()
  await expect(page).toHaveTitle('Message arrived · Polvo')
  await look(page, 'setup-is-this-you')
  // A click counts once the rows stood still for a moment.
  await page.waitForTimeout(600)
  await page.getByRole('button', { name: 'Yes, allow me: ANN' }).click()
  await expect(now(page).getByRole('heading')).toHaveText('Ask it something')
  await arrive(page, 'dm', 'ANN', 'What can you do?')
  await expect(now(page).getByRole('heading')).toHaveText('Try it in a channel')
  await expect(page.getByRole('button', { name: 'Open the chat' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Skip the rest' })).toBeVisible()
  await arrive(page, 'mention', 'ANN', 'hi')
  await expect(title(page, 'Demo works')).toBeVisible()
  await expect(page).toHaveTitle('Demo works · Polvo')
  await look(page, 'setup-works')
  await page.getByRole('button', { name: 'Done', exact: true }).click()

  // The page of the extension, from where the setup opens again at its end.
  await expect(page.getByRole('heading', { name: 'Events' })).toBeVisible()
  await expect(page.getByText('Setup is not finished.')).toHaveCount(0)
  await look(page, 'setup-page-after')
  await page.getByRole('button', { name: 'Open the setup' }).click()
  await expect(title(page, 'Demo works')).toBeVisible()
  await page.getByRole('button', { name: 'Open the chat' }).first().click()
  await expect(page.getByRole('region', { name: 'Chat with Polvo' })).toBeVisible()
})

/** Stands in for GitHub: pull request 2 is of the token's account, and its last commit has a failed job. */
async function fakeGitHub(commit: string) {
  const comments: { user: { id: number }; body: string }[] = []
  const user = { id: 7, login: 'octobot' }
  const job = { name: 'test', conclusion: 'failure', html_url: 'https://github.com/job/2', steps: [] }
  const run = { id: 10, workflow_id: 1, event: 'push', name: 'CI', conclusion: 'failure', html_url: '' }
  const pull = { html_url: '', title: 'Update', body: 'Why', state: 'open', user, head: { ref: 'update', sha: commit } }
  const server = createServer(async (request, response) => {
    let sent = ''
    for await (const piece of request) sent += piece
    if (request.method === 'POST') comments.push({ user, body: JSON.parse(sent).body })
    const path = request.url!.split('?')[0]
    const answer = path.endsWith('/user')
      ? user
      : path.endsWith('/jobs')
        ? { jobs: [job] }
        : path.endsWith('/actions/runs')
          ? { workflow_runs: [run] }
          : path.endsWith('/comments')
            ? request.method === 'POST' ? { html_url: 'https://github.com/comment/1' } : comments
            : pull
    response.setHeader('Content-Type', 'application/json').end(JSON.stringify(answer))
  })
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
  const { port } = server.address() as { port: number }
  return { url: `http://127.0.0.1:${port}`, comments, stop: () => server.close() }
}

test('GitHub, from a token to a comment on a pull request whose checks failed', async ({ page }) => {
  test.setTimeout(90_000)
  const body = (name: string) => JSON.parse(readFileSync(`apps/server/tests/fixtures/github/${name}.json`, 'utf8'))
  const failed = body('check_suite.completed')
  failed.check_suite.conclusion = 'failure'
  const gitHub = await fakeGitHub(failed.check_suite.head_sha)
  process.env.GITHUB_API_URL = gitHub.url
  try {
    await start(page, 4334, '--public-url', 'https://polvo.example.com')
    const info = async () => {
      const { extensions } = await api(page, 'GET', `/spaces/${spaceId}/extensions`)
      return extensions.find((one: { id: string }) => one.id === 'github')
    }
    const deliver = async (message: object, secret = SECRET) => {
      const text = JSON.stringify(message)
      const signature = createHmac('sha256', secret).update(text).digest('hex')
      const { pathname } = new URL((await info()).webhook_url)
      const headers = { 'x-hub-signature-256': `sha256=${signature}` }
      return (await fetch(polvo.url + pathname, { method: 'POST', headers, body: text })).status
    }
    await openDemo(page)
    await page.getByRole('button', { name: 'All extensions' }).click()
    await page.getByRole('button', { name: /^GitHub/ }).click()

    // The token and the secret come before the address.
    await expect(now(page).getByRole('heading')).toHaveText('Make a token for the agents')
    const address = (await info()).webhook_url as string
    await expect(page.getByText('may never start for what the agents push themselves')).toBeVisible()
    await expect(page.getByText(address)).toHaveCount(0)
    await look(page, 'github-1-token')
    await page.getByText('The repository is not in GitHub').click()
    await look(page, 'github-1-token-help')
    await paste(page, 'Access token', 'github_pat_made-up')
    await expect(now(page).getByRole('heading')).toHaveText('Make up a secret')
    await expect(page.getByText(address)).toHaveCount(0)
    await look(page, 'github-2-secret')
    await paste(page, 'Webhook secret', SECRET)
    await expect(now(page).getByRole('heading')).toHaveText('Add the webhook on GitHub')
    await expect(page.getByText(address, { exact: true })).toBeVisible()
    await look(page, 'github-3-webhook')

    // The secret on GitHub is another one, and then it is right: GitHub sees that its ping passed.
    expect(await deliver(body('ping'), 'another')).toBe(401)
    await expect(page.getByText('GitHub asked, but the Webhook secret does not match.')).toBeVisible()
    await look(page, 'github-3-wrong-secret')
    expect(await deliver(body('ping'))).toBe(200)
    await expect(now(page)).toHaveCount(0)
    await look(page, 'github-4-connected')
    await page.getByRole('button', { name: 'Continue' }).click()

    // A finished check is no message, and nobody waits for an answer.
    await expect(title(page, 'Which agent works for GitHub?')).toBeFocused()
    await expect(page.locator('.setup')).not.toContainText(/message|answer/i, { useInnerText: true })
    await page.getByText('Read the exact file that you approve').click()
    await expect(page.getByRole('region', { name: 'workflows/explain-failed-checks.yaml' })).toContainText('once_per_commit')
    await expect(page.getByRole('listitem').filter({ hasText: 'At first, nothing starts' })).toBeVisible()
    await look(page, 'github-5-agent')
    await page.getByRole('button', { name: 'Let Polvo do this' }).click()

    // Who sent it is not on the list yet. Once allowed, the next end of the checks gets its comment.
    await expect(page.getByText('Nobody yet, so nobody can start work.')).toBeVisible()
    await expect(page.getByText('Nothing starts until you allow someone')).toBeVisible()
    await expect(page.getByText('Nobody yet. Whoever is refused')).toBeVisible()
    await look(page, 'github-6-nobody-allowed')
    expect(await deliver(failed)).toBe(200)
    await expect(page.getByText('Sender: Codertocat')).toBeVisible()
    await expect(page.getByText('Something arrived from GitHub, but nothing started')).toBeVisible()
    await look(page, 'github-7-refused')
    expect(gitHub.comments).toEqual([])
    // One click from Allow, by keyboard too.
    await page.getByRole('button', { name: 'See who sent it' }).press('Enter')
    const allow = page.getByRole('button', { name: `Allow ${failed.sender.id}` })
    await expect(page.locator('strong', { hasText: 'Refused lately' })).toBeFocused()
    await expect(allow).toBeInViewport()
    await shots(page, 'github-8-at-allow')
    await page.keyboard.press('Tab')
    await expect(allow).toBeFocused()
    await page.keyboard.press('Enter')
    await expect(page.getByText('nothing started')).toHaveCount(0)
    await expect(page.getByText('Nothing starts until you allow')).toHaveCount(0)
    const again = async (time: string) => {
      failed.check_suite.updated_at = time
      expect(await deliver(failed)).toBe(200)
    }
    await again('2019-05-15T16:00:00Z')
    await expect.poll(() => gitHub.comments.length, { timeout: 20_000 }).toBe(1)
    expect(gitHub.comments[0].body).toMatch(new RegExp(`<!-- polvo:github.comment ${failed.check_suite.head_sha} -->$`))

    // The checks fail once more on the same commit: that run ends with nothing to do.
    await again('2019-05-15T17:00:00Z')
    const runs = async () => {
      const { threads } = await api(page, 'GET', `/spaces/${spaceId}`)
      const lists = await Promise.all(
        threads.map((one: { id: string }) => api(page, 'GET', `/spaces/${spaceId}/workflows/runs?origin_thread_id=${one.id}`)),
      )
      return lists.flatMap(({ runs }) => runs).map((run: { state: string }) => run.state)
    }
    await expect.poll(runs, { timeout: 20_000 }).toEqual(['done', 'done'])
    expect(gitHub.comments).toHaveLength(1)
  } finally {
    delete process.env.GITHUB_API_URL
    gitHub.stop()
  }
})

test('when nothing comes for a minute, the page says what to look at, and the next part opens', async ({ page }) => {
  await page.clock.install()
  await start(page, 4322, '--public-url', 'https://polvo.example.com')
  await openDemo(page)
  await paste(page, 'Signing secret', SECRET)
  await expect(page.getByText('Waiting for Demo’s check…')).toBeVisible()
  await expect(page.getByLabel('Bot token')).toHaveCount(0)
  await page.clock.runFor(61_000)
  await expect(page.getByText('Nothing yet. Check these, in this order:')).toBeVisible()
  await expect(page.getByText((await demo(page)).webhook_url, { exact: true })).toBeVisible()
  await look(page, 'setup-late')

  // A value that no field takes is refused before it is sent. The space can connect without the check.
  await paste(page, 'Bot token', 'something-else')
  await expect(page.getByRole('alert')).toHaveText('This is not the Bot token: that starts with demo-.')
  await expect(page.getByLabel('Bot token')).toHaveAttribute('aria-invalid', 'true')
  await look(page, 'setup-wrong-value')
  await page.getByLabel('Bot token').fill(TOKEN)
  await page.keyboard.press('Tab')
  await expect(page.getByText('Demo has not checked the address yet.')).toBeVisible()

  // Starting over deletes what was saved.
  await page.getByRole('button', { name: 'Start over' }).click()
  const sheet = page.getByRole('dialog', { name: 'Start over with Demo?' })
  await look(page, 'setup-start-over')
  await sheet.getByRole('button', { name: 'Start over' }).click()
  await expect(sheet).toHaveCount(0)
  await expect(now(page).getByRole('heading')).toHaveText('Make the app')
  expect((await demo(page)).credentials).toMatchObject([{ set: false }, { set: false }])
})

test('without a public address, a space can post, and learns what answers need', async ({ page }) => {
  await start(page, 4323)
  await openDemo(page)
  await expect(title(page, 'What should Demo do here?')).toBeFocused()
  await page.getByRole('button', { name: /^Post and answer/ }).click()
  await expect(page.getByText('polvo --public-url')).toBeVisible()
  await page.getByRole('button', { name: 'Check again' }).click()
  await expect(page.locator('.setup-bar')).toContainText('There is still no public address.')
  await look(page, 'setup-no-address')
  await page.getByRole('button', { name: /^Only post/ }).click()
  await page.getByRole('button', { name: 'Continue' }).click()

  // Nothing here is about events: no secret for them, no check, and an app that only posts.
  await expect(title(page, 'Connect Demo')).toBeFocused()
  await expect(page.getByText('It can only post.')).toBeVisible()
  const link = await page.getByRole('link', { name: 'Create the app' }).getAttribute('href')
  expect(new URL(link!).searchParams.get('manifest')).toBe('posts: true\n')
  await expect(page.getByLabel('Signing secret')).toHaveCount(0)
  await expect(page.getByRole('list', { name: 'Steps of the setup' })).toHaveCount(0)
  await look(page, 'setup-only-post')

  // Agents cannot reach the service without the network of the space.
  await api(page, 'PATCH', `/spaces/${spaceId}`, { network: false })
  await openDemo(page)
  await page.getByRole('button', { name: /^Only post/ }).click()
  await page.getByRole('button', { name: 'Continue' }).click()
  await paste(page, 'Bot token', TOKEN)
  await expect(page.getByRole('button', { name: 'Replace the Bot token' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Done', exact: true })).toBeDisabled()
  await look(page, 'setup-network-off')
  await page.getByRole('button', { name: 'Turn it on' }).click()
  await page.getByRole('button', { name: 'Done', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Events' })).toBeVisible()
  await expect(page.getByText('Setup is not finished.')).toHaveCount(0)
  expect(await demo(page)).toMatchObject({ state: 'connected', credentials: [{ set: true }, { set: false }] })
})

test('when someone else is allowed already, the owner still sees their own message', async ({ page }) => {
  test.setTimeout(90_000)
  await page.clock.install()
  await start(page, 4324, '--public-url', 'https://polvo.example.com')
  await openDemo(page)
  await paste(page, 'Signing secret', SECRET)
  await expect(page.getByText('Waiting for Demo’s check…')).toBeVisible()
  expect(await check(page)).toBe(200)
  await paste(page, 'Bot token', TOKEN)
  await page.getByRole('button', { name: 'Continue' }).click()
  await page.getByRole('button', { name: 'Let Polvo answer' }).click()

  // A step without help has nothing to check.
  await expect(page.getByText('Waiting for your message…')).toBeVisible()
  await page.clock.runFor(61_000)
  await expect(page.getByText('Waiting for your message…')).toBeVisible()
  await expect(page.getByText('Check these')).toHaveCount(0)

  // The owner allows the wrong person, and writes again.
  await arrive(page, 'dm', 'BOB', 'hello from Bob')
  await expect(page.getByText('hello from Bob')).toBeVisible()
  await page.waitForTimeout(600)
  await page.getByRole('button', { name: 'Yes, allow me: BOB' }).click()
  await expect(now(page).getByRole('heading')).toHaveText('Ask it something')
  await expect(page.getByText('Is this you?')).toHaveCount(0)
  await arrive(page, 'dm', 'ANN', 'hello from Ann')
  await expect(now(page).getByText('Someone wrote. Is this you?')).toBeVisible()
  await expect(now(page).getByText('Write once more.')).toBeVisible()
  await expect(page).toHaveTitle('Message arrived · Polvo')
  await look(page, 'setup-someone-else')
  await page.waitForTimeout(600)
  await page.getByRole('button', { name: 'Yes, allow me: ANN' }).click()
  await expect(page.getByText('Is this you?')).toHaveCount(0)
  await arrive(page, 'dm', 'ANN', 'What can you do?')
  await expect(now(page).getByRole('heading')).toHaveText('Try it in a channel')
})

test('who wrote before a step opened is not offered in it', async ({ page }) => {
  await start(page, 4326, '--public-url', 'https://polvo.example.com')
  await openDemo(page)
  await paste(page, 'Signing secret', SECRET)
  await expect(page.getByText('Waiting for Demo’s check…')).toBeVisible()
  expect(await check(page)).toBe(200)
  await paste(page, 'Bot token', TOKEN)
  await page.getByRole('button', { name: 'Continue' }).click()
  await page.getByRole('button', { name: 'Let Polvo answer' }).click()

  // Three people wrote before the owner says which one they are.
  await expect(page.getByText('Waiting for your message…')).toBeVisible()
  await arrive(page, 'mention', 'CAT', 'hello from Cat')
  await arrive(page, 'dm', 'BOB', 'hello from Bob')
  await arrive(page, 'dm', 'ANN', 'hello from Ann')
  await expect(now(page).getByText('These people wrote. Which one is you?')).toBeVisible()
  await expect(now(page).getByRole('listitem')).toHaveCount(3)
  await page.waitForTimeout(600)
  await page.getByRole('button', { name: 'Yes, allow me: ANN' }).click()

  const nobody = async (step: string) => {
    await expect(now(page).getByRole('heading')).toHaveText(step)
    await expect(now(page).getByText('Waiting for your message…')).toBeVisible()
    await page.waitForTimeout(500)
    await expect(page.getByRole('button', { name: /^Yes, allow me/ })).toHaveCount(0)
    await expect(page).not.toHaveTitle(/Message arrived/)
  }
  await nobody('Ask it something')
  await look(page, 'setup-old-message')

  // What Bob writes from now on is news, also after the owner was away.
  const goAndComeBack = async () => {
    await page.getByRole('button', { name: 'Finish later' }).click()
    await page.getByRole('button', { name: /^Demo/ }).click()
    await page.getByRole('button', { name: 'Open the setup' }).click()
  }
  await goAndComeBack()
  await nobody('Ask it something')
  await arrive(page, 'dm', 'BOB', 'Bob again')
  await expect(now(page).getByText('Bob again')).toBeVisible()
  await expect(page).toHaveTitle('Message arrived · Polvo')
  await goAndComeBack()
  await expect(now(page).getByText('Bob again')).toBeVisible()

  // After a reload nothing says when the step opened, so only what comes then counts.
  await openDemo(page)
  await page.getByRole('button', { name: 'Open the setup' }).click()
  await nobody('Ask it something')

  // The mention from before is not offered in the channel either.
  await arrive(page, 'dm', 'ANN', 'What can you do?')
  await nobody('Try it in a channel')
  await arrive(page, 'mention', 'CAT', 'Cat again')
  await expect(now(page).getByText('Cat again')).toBeVisible()
  await expect(now(page).getByRole('listitem')).toHaveCount(1)
})

test('what a setup saved can be removed, also when the setup cannot go on', async ({ page }) => {
  await start(page, 4325, '--public-url', 'https://polvo.example.com')
  const begin = async () => {
    await openDemo(page)
    await paste(page, 'Signing secret', SECRET)
    await expect(page.getByText('Waiting for Demo’s check…')).toBeVisible()
    // The setup has its own way.
    await expect(page.getByRole('button', { name: 'Start over' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Remove connection' })).toHaveCount(0)
  }
  const remove = async () => {
    await page.getByRole('button', { name: 'Remove connection' }).click()
    const sheet = page.getByRole('dialog', { name: 'Remove the connection of' })
    await sheet.getByRole('button', { name: 'Remove connection' }).click()
    await expect(sheet).toHaveCount(0)
  }

  // Polvo cannot read what it saved: there is no field to fill in.
  await begin()
  const why = 'Polvo cannot read what this space saved for demo.'
  await page.route(`**/spaces/${spaceId}/extensions`, async (route) => {
    const answer = await route.fetch()
    const { extensions, ...rest } = await answer.json()
    const broken = (one: { state: string }) =>
      one.state === 'in_setup' ? { ...one, credentials: [], settings: [], error: why } : one
    await route.fulfill({ response: answer, json: { ...rest, extensions: extensions.map(broken) } })
  })
  await openDemo(page)
  await expect(page.getByRole('alert')).toHaveText(why)
  await expect(page.getByRole('button', { name: 'Open the setup' })).toHaveCount(0)
  await look(page, 'setup-unreadable')
  await remove()
  await page.unrouteAll({ behavior: 'wait' })
  expect(await demo(page)).toMatchObject({ state: 'not_connected' })

  // The steps are broken: the plain form is there, and so is the way out.
  await begin()
  const form = join(polvo.dataDir, 'extensions/demo/app.yaml')
  rmSync(form)
  await openDemo(page)
  await expect(page.getByText('Polvo cannot show the steps of its setup:')).toBeVisible()
  await look(page, 'setup-broken')
  await remove()
  expect(await demo(page)).toMatchObject({ state: 'not_connected', credentials: [{ set: false }, { set: false }] })
  writeFileSync(form, 'address: {{webhook_address}}\n')

  // The folder is gone, and the secrets are still saved.
  await begin()
  rmSync(join(polvo.dataDir, 'extensions/demo'), { recursive: true })
  await openDemo(page)
  await remove()
  await expect(page.getByRole('button', { name: /^demo/i })).toHaveCount(0)
  expect(await demo(page)).toBeUndefined()
})

// A connection that goes away while a page is open is not set up again: only the owner's click asks for an address.
const LOST = 'No answer came in time, so Polvo does not know whether it was removed.'

/** The requests for an address that the page sends from now on. */
function asked(page: Page) {
  const sent: string[] = []
  page.on('request', (request) => request.url().endsWith('/extensions/demo/setup') && sent.push(request.url()))
  return sent
}

/** The server removes the connection, and the page never gets the answer. Its time limit is short here. */
async function loseAnswers(page: Page) {
  await page.addInitScript(() => {
    const timeout = AbortSignal.timeout.bind(AbortSignal)
    AbortSignal.timeout = (ms) => timeout(ms === 30_000 ? 2_000 : ms)
  })
  await page.route('**/extensions/demo', async (route) => {
    if (route.request().method() !== 'DELETE') return route.fallback()
    await route.fetch()
  })
}

test('when the answer to "Start over" is lost, the sentence stays to be read', async ({ page }) => {
  await loseAnswers(page)
  await start(page, 4327, '--public-url', 'https://polvo.example.com')
  await openDemo(page)
  await paste(page, 'Signing secret', SECRET)
  await page.getByRole('button', { name: 'Start over' }).click()
  const sheet = page.getByRole('dialog', { name: 'Start over with Demo?' })
  const sent = asked(page)
  await sheet.getByRole('button', { name: 'Start over' }).click()
  await expect(sheet.getByRole('alert')).toContainText(LOST)
  await expect(page.getByText('Not connected: this space has nothing saved for it.')).toBeVisible()
  await look(page, 'setup-start-over-lost')
  await page.waitForTimeout(500)
  await expect(sheet.getByRole('alert')).toContainText(LOST)
  await sheet.getByRole('button', { name: 'Cancel' }).click()
  await look(page, 'setup-not-connected')
  expect(sent).toEqual([])
  expect(await demo(page)).toMatchObject({ state: 'not_connected' })

  // Nothing was begun, so there is nothing to finish.
  await expect(page.getByRole('button', { name: 'Not now' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Finish later' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Set up again' }).click()
  await expect(now(page).getByRole('heading')).toHaveText('Make the app')
  expect(await demo(page)).toMatchObject({ state: 'in_setup' })
})

test('when the answer to "Remove connection" is lost, nothing is set up again', async ({ page }) => {
  await loseAnswers(page)
  await start(page, 4328, '--public-url', 'https://polvo.example.com')
  await api(page, 'PUT', `/spaces/${spaceId}/extensions/demo`, { credentials: { token: TOKEN } })
  await openDemo(page)
  await page.getByRole('button', { name: 'Remove connection' }).click()
  const sheet = page.getByRole('dialog', { name: 'Remove the connection of' })
  const sent = asked(page)
  await sheet.getByRole('button', { name: 'Remove connection' }).click()
  await expect(sheet.getByRole('alert')).toContainText(LOST)
  await sheet.getByRole('button', { name: 'Cancel' }).click()
  await expect(page.locator('.extension-title')).toContainText('Not connected')
  await look(page, 'setup-removed-lost')
  await page.waitForTimeout(500)
  expect(sent).toEqual([])
  expect(await demo(page)).toMatchObject({ state: 'not_connected' })

  // The way back into the setup is a click.
  await page.getByRole('button', { name: 'Open the setup' }).click()
  await expect(now(page).getByRole('heading')).toHaveText('Make the app')
  expect(await demo(page)).toMatchObject({ state: 'in_setup' })
})

test('a removal elsewhere leaves another tab not connected, with what was typed there', async ({ page, context }) => {
  await start(page, 4329, '--public-url', 'https://polvo.example.com')
  const remove = () => api(page, 'DELETE', `/spaces/${spaceId}/extensions/demo`)

  // A tab at the setup.
  const other = await context.newPage()
  await openDemo(other)
  await other.getByLabel('Signing secret').fill('typed-and-not-saved')
  const sent = asked(other)
  await remove()
  await expect(other.getByText('Not connected: this space has nothing saved for it.')).toBeVisible()
  await other.waitForTimeout(500)
  expect(sent).toEqual([])
  expect(await demo(page)).toMatchObject({ state: 'not_connected' })
  await other.getByRole('button', { name: 'Set up again' }).click()
  await expect(other.getByLabel('Signing secret')).toHaveValue('typed-and-not-saved')

  // A tab at the page of a connected one.
  await api(page, 'PUT', `/spaces/${spaceId}/extensions/demo`, { credentials: { token: TOKEN } })
  await openDemo(other)
  await expect(other.locator('.extension-title')).toContainText('Connected')
  sent.length = 0
  await remove()
  await expect(other.locator('.extension-title')).toContainText('Not connected')
  await other.waitForTimeout(500)
  expect(sent).toEqual([])
  expect(await demo(page)).toMatchObject({ state: 'not_connected' })
})

test('a setup that was started elsewhere opens from the page of the extension', async ({ page }) => {
  await start(page, 4330, '--public-url', 'https://polvo.example.com')
  const path = `/spaces/${spaceId}/extensions/demo`
  await api(page, 'PUT', path, { credentials: { token: TOKEN } })
  await openDemo(page)
  await expect(page.locator('.extension-title')).toContainText('Connected')

  // The page reads the list again only when both changes are made.
  let release = () => {}
  const made = new Promise<void>((done) => (release = done))
  await page.route(`**/spaces/${spaceId}/extensions`, async (route) => {
    await made
    await route.continue()
  })
  await api(page, 'DELETE', path)
  await api(page, 'PUT', `${path}/setup`, { credentials: { signing_secret: SECRET } })
  release()

  await expect(page.locator('.extension-title')).toContainText('Setup not finished')
  await look(page, 'setup-page-half')
  await page.getByRole('button', { name: 'Open the setup' }).click()
  await expect(now(page).getByRole('heading')).toHaveText('Let Demo check the address')
})
