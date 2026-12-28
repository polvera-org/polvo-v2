import { createHash } from 'node:crypto'
import { mkdtempSync, rmSync, symlinkSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'
import { mention, SIGNING_SECRET, writeDemo } from './demoExtension'

const ANSWER = 'steps: [{ id: reply, type: agent_turn, with: { chat: origin } }]\n'

/** A first run with the teammates `names`, with the main agent's chat open. */
async function team(page: Page, polvo: Polvo, ...names: string[]) {
  await page.setViewportSize({ width: 1300, height: 900 })
  await signIn(page, polvo)
  await skipOnboarding(page)
  const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
  const space = `${polvo.url}/api/v1/spaces/${spaces[0].id}`
  const headers = { Origin: polvo.url }
  for (const name of names) {
    const added = await page.request.post(`${space}/agents`, { headers, data: { name, role: 'Helps' } })
    expect(added.ok()).toBe(true)
  }
  await page.reload()
  const main = page.getByRole('region', { name: 'Chat with Polvo' })
  await expect(main).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
  return { space, headers, main }
}

/** A chat, and the parts of it that Send now is about. */
function partsOf(page: Page, agent: string) {
  const chat = page.getByRole('region', { name: `Chat with ${agent}` })
  return {
    chat,
    composer: chat.getByRole('textbox', { name: `Message ${agent}` }),
    queue: chat.getByRole('region', { name: 'Queued messages' }),
    stop: chat.getByRole('button', { name: 'Stop run' }),
    dialog: page.getByRole('dialog'),
  }
}

test("Send now asks before it stops a teammate's task, and keeps what waits until then", async ({ page }) => {
  // Each turn of the scripted agent takes four delays.
  test.setTimeout(120_000)
  const polvo = await startPolvo(4266, 4000)
  try {
    const { main } = await team(page, polvo, 'Ada')
    await main.getByRole('textbox', { name: 'Message Polvo' }).fill('delegate to ada: Build the sign-in page')
    await main.getByRole('button', { name: 'Send message' }).click()
    const card = main.getByLabel('Delegated work')
    await card.getByRole('button', { name: 'Open chat' }).click({ timeout: 20_000 })
    const { chat, composer, queue, stop, dialog } = partsOf(page, 'Ada')
    await expect(stop).toBeVisible()
    await composer.fill('Are you there?')
    await composer.press('Enter')
    const sendNow = queue.getByRole('button', { name: 'Send queued message now' })

    await sendNow.click()
    await expect(dialog.getByRole('heading', { name: 'Stop this task?' })).toBeVisible()
    await expect(dialog).toContainText(
      'Ada is working on a task from Polvo. Sending now stops it, and Polvo will not get the result.',
    )
    const keep = dialog.getByRole('button', { name: 'Keep waiting' })
    await expect(keep).toBeFocused()
    await shots(page, 'send-now-asks')

    // Escape, the button and a press beside the dialog leave the message queued, and the agent at work.
    await page.keyboard.press('Escape')
    await expect(dialog).toHaveCount(0)
    await expect(composer).toBeFocused()
    await sendNow.click()
    await keep.press('Enter')
    await expect(dialog).toHaveCount(0)
    await sendNow.click()
    await page.mouse.click(5, 5)
    await expect(dialog).toHaveCount(0)
    await expect(queue.getByRole('listitem')).toHaveText(['Are you there?'])
    await expect(stop).toBeVisible()

    // With nothing to send, the shortcut stops nothing, so it does not ask. With a text, the text
    // waits with the rest.
    await composer.fill('And the tests?')
    await composer.press('ControlOrMeta+Enter')
    await expect(dialog).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(queue.getByRole('listitem')).toHaveText(['Are you there?', 'And the tests?'])
    await expect(composer).toHaveValue('')

    await queue.getByRole('button', { name: 'Send all 2 queued messages now' }).press('Enter')
    await page.keyboard.press('Tab')
    await expect(dialog.getByRole('button', { name: 'Stop and send' })).toBeFocused()
    await page.keyboard.press('Enter')
    await expect(dialog).toHaveCount(0)
    await expect(queue).toHaveCount(0)
    await expect(composer).toBeFocused()
    await expect(chat.locator('.pv-content-bubble')).toContainText('And the tests?')
    await expect(card.locator('.pv-delegation-step')).toHaveAttribute('data-state', 'Failed')

    // The turn that answers the owner is nobody else's: Send now is as everywhere.
    await expect(stop).toBeVisible()
    await composer.fill('One more')
    await composer.press('Enter')
    await sendNow.click()
    await expect(queue).toHaveCount(0)
    await expect(dialog).toHaveCount(0)

    // And so is Stop.
    await stop.click()
    await expect(stop).toHaveCount(0)
    await expect(dialog).toHaveCount(0)
  } finally {
    await polvo.stop()
  }
})

test("Stop asks before it stops a teammate's task", async ({ page }) => {
  test.setTimeout(90_000)
  const polvo = await startPolvo(4272, 4000)
  try {
    const { main } = await team(page, polvo, 'Ada')
    await main.getByRole('textbox', { name: 'Message Polvo' }).fill('delegate to ada: Build the sign-in page')
    await main.getByRole('button', { name: 'Send message' }).click()
    const card = main.getByLabel('Delegated work')
    await card.getByRole('button', { name: 'Open chat' }).click({ timeout: 20_000 })
    const { composer, stop, dialog } = partsOf(page, 'Ada')

    await stop.click()
    await expect(dialog.getByRole('heading', { name: 'Stop this task?' })).toBeVisible()
    await expect(dialog).toContainText(
      'Ada is working on a task from Polvo. Stopping it now means Polvo will not get the result.',
    )
    const keep = dialog.getByRole('button', { name: 'Keep working' })
    await expect(keep).toBeFocused()
    await shots(page, 'stop-asks')

    // Every way out leaves the agent at work.
    await page.keyboard.press('Escape')
    await expect(dialog).toHaveCount(0)
    await stop.press('Enter')
    await keep.press('Enter')
    await expect(dialog).toHaveCount(0)
    await expect(stop).toBeFocused()
    await stop.press('Space')
    await page.mouse.click(5, 5)
    await expect(dialog).toHaveCount(0)
    await expect(stop).toBeEnabled()

    await stop.press('Enter')
    await dialog.getByRole('button', { name: 'Stop', exact: true }).click()
    await expect(dialog).toHaveCount(0)
    await expect(composer).toBeFocused()
    await expect(stop).toHaveCount(0)
    await expect(card.locator('.pv-delegation-step')).toHaveAttribute('data-state', 'Failed')
  } finally {
    await polvo.stop()
  }
})

test('after a stop that fails, the agent is at work as before and Stop works again', async ({ page }) => {
  test.setTimeout(90_000)
  const polvo = await startPolvo(4274, 4000)
  try {
    const { main } = await team(page, polvo, 'Ada')
    await main.getByRole('textbox', { name: 'Message Polvo' }).fill('delegate to ada: Build the sign-in page')
    await main.getByRole('button', { name: 'Send message' }).click()
    const card = main.getByLabel('Delegated work')
    await card.getByRole('button', { name: 'Open chat' }).click({ timeout: 20_000 })
    const { chat, composer, queue, stop, dialog } = partsOf(page, 'Ada')
    await composer.fill('Are you there?')
    await composer.press('Enter')
    await page.route('**/commands', (route) =>
      route.request().postDataJSON().command === 'cancel' ? route.abort() : route.continue(),
    )
    const confirm = dialog.getByRole('button', { name: 'Stop', exact: true })

    await stop.click()
    await confirm.click()
    await expect(chat.getByRole('alert')).toBeVisible()
    await expect(stop).toBeEnabled()
    await expect(stop).toHaveText('Stop')
    await queue.getByRole('button', { name: 'Send queued message now' }).click()
    await expect(dialog.getByRole('heading', { name: 'Stop this task?' })).toBeVisible()
    await page.keyboard.press('Escape')
    await shots(page, 'stop-failed')

    await page.unroute('**/commands')
    await stop.click()
    await confirm.click()
    await expect(card.locator('.pv-delegation-step')).toHaveAttribute('data-state', 'Failed')
  } finally {
    await polvo.stop()
  }
})

for (const [button, port] of [['Send queued message now', 4267], ['Stop run', 4273]] as const) {
  test(`the question of "${button}" goes when the task ends by itself, and the queue is sent`, async ({ page }) => {
    test.setTimeout(90_000)
    const polvo = await startPolvo(port, 2500)
    try {
      const { main } = await team(page, polvo, 'Ada')
      await main.getByRole('textbox', { name: 'Message Polvo' }).fill('delegate to ada: Build the sign-in page')
      await main.getByRole('button', { name: 'Send message' }).click()
      const card = main.getByLabel('Delegated work')
      await card.getByRole('button', { name: 'Open chat' }).click({ timeout: 20_000 })
      const { chat, composer, queue, stop, dialog } = partsOf(page, 'Ada')
      await composer.fill('Are you there?')
      await composer.press('Enter')
      await chat.getByRole('button', { name: button }).click()
      await expect(dialog).toBeVisible()

      await expect(dialog).toHaveCount(0, { timeout: 30_000 })
      await expect(chat.locator('.pv-content-bubble')).toContainText('Are you there?')
      await expect(queue).toHaveCount(0)
      await expect(card.locator('.pv-delegation-step')).toHaveAttribute('data-state', 'Done')
      // The turn that answers what waited is at work: nothing stopped it.
      await expect(stop).toBeVisible()
    } finally {
      await polvo.stop()
    }
  })
}

test("Send now in the chat of a workflow's step says what becomes of the step", async ({ page }) => {
  test.setTimeout(90_000)
  const polvo = await startPolvo(4268, 3000)
  try {
    const { space, headers, main } = await team(page, polvo, 'Inter')
    // No `retry`: a step that has one starts over in a new chat.
    const text = `steps:
  - id: build
    type: agent_turn
    with: { agent: inter, task: Build the change. }
`
    const saved = await page.request.post(`${space}/file`, {
      headers,
      data: { root: 'workflows', path: 'solo.yaml', text },
    })
    expect(saved.ok()).toBe(true)
    await main.getByRole('textbox', { name: 'Message Polvo' }).fill('run workflow solo: The sign-in page')
    await main.getByRole('button', { name: 'Send message' }).click()
    const step = main.getByLabel('Workflow solo').locator('.pv-delegation-step')
    await step.getByRole('button', { name: 'Open chat' }).click({ timeout: 20_000 })
    const { composer, queue, stop, dialog } = partsOf(page, 'Inter')
    await stop.click()
    await expect(dialog.getByRole('heading', { name: 'Stop this step?' })).toBeVisible()
    await expect(dialog).toContainText(
      'Inter is working on a step of a workflow. Stopping it now fails the step, unless the workflow retries it.',
    )
    await shots(page, 'stop-asks-step')
    await dialog.getByRole('button', { name: 'Keep working' }).click()
    await composer.fill('Are you there?')
    await composer.press('Enter')
    await queue.getByRole('button', { name: 'Send queued message now' }).click()
    await expect(dialog.getByRole('heading', { name: 'Stop this step?' })).toBeVisible()
    await expect(dialog).toContainText(
      'Inter is working on a step of a workflow. Sending now stops it, and the step fails unless the workflow retries it.',
    )
    await shots(page, 'send-now-asks-step')
    await dialog.getByRole('button', { name: 'Stop and send' }).click()
    await expect(step).toHaveAttribute('data-state', 'Failed', { timeout: 20_000 })
  } finally {
    await polvo.stop()
  }
})

/** Connects the demo extension and turns on a `chat: origin` workflow for its mentions. */
async function answerMentions(page: Page, polvo: Polvo, space: string, headers: Record<string, string>) {
  writeDemo(polvo)
  const send = async (method: string, path: string, data?: unknown) => {
    const answer = await page.request.fetch(`${space}${path}`, { method, headers, data })
    expect(answer.ok(), await answer.text()).toBe(true)
    return answer.json()
  }
  await send('PUT', '/extensions/demo', { credentials: { token: 'made-up', signing_secret: SIGNING_SECRET } })
  await send('POST', '/file', { root: 'workflows', path: 'answer.yaml', text: ANSWER })
  const { agents } = await send('GET', '')
  const sha256 = createHash('sha256').update(ANSWER).digest('hex')
  await send('PUT', '/extensions/demo/events/demo.mention/workflows/answer', { agent_id: agents[0].id, sha256 })
  await send('PUT', '/extensions/demo/allowlist/ANN')
}

test('Send now asks in a chat whose turn is a step, also when the workflows did not load', async ({ page }) => {
  test.setTimeout(120_000)
  // What runs `receive` is the stand-in of the server tests, not a sandbox.
  const bin = mkdtempSync(join(tmpdir(), 'polvo-sandbox-'))
  const sandbox = join(bin, 'sandbox')
  symlinkSync(resolve('apps/server/tests/fixtures/fake_action_sandbox.sh'), sandbox)
  process.env.POLVO_SANDBOX_COMMAND = sandbox
  const polvo = await startPolvo(4269, 3000)
  try {
    const { space, headers } = await team(page, polvo)
    await page.route('**/workflows/runs?*', (route) => route.abort())
    await answerMentions(page, polvo, space, headers)
    const { composer, queue, stop, dialog } = partsOf(page, 'Polvo')
    const asks = async () => {
      await composer.fill('Are you there?')
      await composer.press('Enter')
      await queue.getByRole('button', { name: 'Send queued message now' }).click()
      await expect(dialog.getByRole('heading', { name: 'Stop this step?' })).toBeVisible()
    }

    // A chat that is opened while the step runs.
    await mention(polvo, 'ANN', 'Is it up?')
    await page.getByRole('list', { name: 'Polvo chats' }).getByRole('button', { name: 'demo: Is it up?' }).click()
    await expect(stop).toBeVisible()
    await asks()
    await dialog.getByRole('button', { name: 'Keep waiting' }).click()
    // The step ends, and what waited is the owner's turn.
    await expect(queue).toHaveCount(0, { timeout: 30_000 })
    await expect(stop).toBeVisible()
    await composer.fill('One more')
    await composer.press('Enter')
    await queue.getByRole('button', { name: 'Send queued message now' }).click()
    await expect(queue).toHaveCount(0)
    await expect(dialog).toHaveCount(0)
    await expect(stop).toHaveCount(0, { timeout: 30_000 })

    // A step that starts in the open chat.
    await mention(polvo, 'ANN', 'And now?')
    await expect(stop).toBeVisible()
    await asks()
    await dialog.getByRole('button', { name: 'Stop and send' }).click()
    await expect(queue).toHaveCount(0)
  } finally {
    delete process.env.POLVO_SANDBOX_COMMAND
    await polvo.stop()
    rmSync(bin, { recursive: true, force: true })
  }
})
