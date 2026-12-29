import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { shots, signIn, skipOnboarding, startPolvo } from './polvo'

test('a workflow run shows as a card in the turn that started it, stops, and goes on from a retry', async ({
  page,
}) => {
  // The scripted agent starts the saved workflow of each line "run workflow <name>: <input>".
  test.setTimeout(120_000)
  const polvo = await startPolvo(4296, 500)
  try {
    await page.setViewportSize({ width: 1300, height: 900 })
    await signIn(page, polvo)
    await skipOnboarding(page)
    const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    const space = `${polvo.url}/api/v1/spaces/${spaces[0].id}`
    const headers = { Origin: polvo.url }
    for (const name of ['Inter', 'Vero']) {
      const added = await page.request.post(`${space}/agents`, { headers, data: { name, role: 'Helps' } })
      expect(added.ok()).toBe(true)
    }
    // The example of the docs, saved in the space as an agent would save it.
    const text = readFileSync('docs/workflows/build-review.yaml', 'utf8')
    const saved = await page.request.post(`${space}/file`, {
      headers,
      data: { root: 'workflows', path: 'build-review.yaml', text },
    })
    expect(saved.ok()).toBe(true)
    await page.reload()
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const card = chat.getByLabel('Workflow build-review')
    const step = (name: string) => card.locator('.pv-delegation-step').filter({ hasText: name })
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })

    await chat.getByRole('textbox', { name: 'Message Polvo' }).fill('run workflow build-review: The sign-in page')
    await chat.getByRole('button', { name: 'Send message' }).click()

    // One card in that turn, a row for each step; the first teammate works, the others wait.
    await expect(card).toHaveCount(1, { timeout: 10_000 })
    await expect(card.locator('.pv-delegation-step')).toHaveCount(4)
    await expect(card).toContainText('0 of 4 done')
    await expect(step('Build the change')).toHaveAttribute('data-state', 'Working')
    await expect(step('Build the change')).toContainText('Inter')
    await expect(step('Review the change')).toHaveAttribute('data-state', 'Waiting')
    await expect(step('changes-wanted')).toContainText('Condition')
    await expect(step('Build the change').getByRole('button', { name: 'Open chat' })).toBeVisible()
    await shots(page, 'workflow-working')

    // Stop ends the running step. Only then can it be tried again.
    await card.getByRole('button', { name: 'Stop' }).click()
    await expect(step('Build the change')).toHaveAttribute('data-state', 'Stopped', { timeout: 20_000 })
    await expect(card).toContainText('0 of 4 done · stopped')
    await expect(card.getByRole('button', { name: 'Stop' })).toHaveCount(0)
    const ends = chat.locator('.pv-teammate')
    await expect(ends.first()).toContainText('Workflow · stopped', { timeout: 20_000 })
    await shots(page, 'workflow-stopped')

    // The retry takes the run up again, and it goes on to its end: the scripted reviewer repeats its
    // task, which names "VERDICT: CHANGES", so the fix runs too.
    await step('Build the change').getByRole('button', { name: 'Retry' }).click()
    await expect(step('Build the change')).toHaveAttribute('data-state', 'Working')
    await expect(card).toContainText('4 of 4 done', { timeout: 60_000 })
    await expect(card.locator('[data-state="Done"]')).toHaveCount(4)
    await expect(card.getByRole('button', { name: 'Retry' })).toHaveCount(0)
    // One message for the whole run, not one for each step.
    await expect(ends).toHaveCount(2, { timeout: 20_000 })
    await expect(ends.last()).toContainText('Workflow · result')
    await expect(ends.last()).toContainText('Workflow build-review: done')
    await shots(page, 'workflow-done')

    // The card opens the chat of a step, where the task came from the main agent's chat.
    await step('Review the change').getByRole('button', { name: 'Open chat' }).click()
    const given = page.getByRole('region', { name: 'Chat with Vero' })
    await expect(given.locator('.pv-teammate').first()).toContainText('Polvo · task')
    await expect(given.locator('.pv-teammate').first()).toContainText('Result of build:')

    // The saved file draws its steps as a graph in Files.
    const explorer = page.locator('.explorer')
    await explorer.getByRole('button', { name: 'Expand Workflows', exact: true }).click()
    await explorer.getByRole('button', { name: 'build-review.yaml', exact: true }).click()
    const file = page.getByRole('region', { name: 'build-review.yaml', exact: true })
    const graph = file.getByRole('region', { name: 'build-review' })
    await expect(graph).toContainText('Build the change described in the input.')
    await expect(graph).toContainText('If review contains "VERDICT: CHANGES"')
    // A workflow has no phases: no heading stands over its steps.
    await expect(graph.locator('.flow-phase')).toHaveCount(0)
    await expect(file.getByRole('article')).toContainText('type: agent_turn')
    await shots(page, 'workflow-file')
  } finally {
    await polvo.stop()
  }
})

test('a chat whose workflow runs is not deleted, and the dialog leads to its Stop', async ({ page }) => {
  test.setTimeout(60_000)
  const polvo = await startPolvo(4297, 1_500)
  try {
    await page.setViewportSize({ width: 1300, height: 900 })
    await signIn(page, polvo)
    await skipOnboarding(page)
    const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    const space = `${polvo.url}/api/v1/spaces/${spaces[0].id}`
    const headers = { Origin: polvo.url }
    const added = await page.request.post(`${space}/agents`, { headers, data: { name: 'Inter', role: 'Helps' } })
    expect(added.ok()).toBe(true)
    const text = 'steps: [{ id: build, type: agent_turn, with: { agent: inter, task: Build it } }]'
    const data = { root: 'workflows', path: 'solo.yaml', text }
    expect((await page.request.post(`${space}/file`, { headers, data })).ok()).toBe(true)
    await page.reload()

    const rows = page.getByRole('list', { name: 'Polvo chats' }).getByRole('listitem')
    await page.getByRole('button', { name: 'Actions for Polvo' }).click()
    await page.getByRole('button', { name: 'Create new chat' }).click()
    await expect(rows).toHaveCount(2)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
    await chat.getByRole('textbox', { name: 'Message Polvo' }).fill('run workflow solo: The page')
    await chat.getByRole('button', { name: 'Send message' }).click()
    const card = chat.getByLabel('Workflow solo')
    await expect(card).toContainText('0 of 1 done', { timeout: 20_000 })

    // Another chat is open when the owner asks.
    await rows.first().getByRole('button').first().click()
    await expect(card).toHaveCount(0)
    const askToDelete = async () => {
      await rows.nth(1).hover()
      await rows.nth(1).getByRole('button', { name: /^Actions for/ }).click()
      await page.getByRole('button', { name: 'Delete conversation' }).click()
    }
    const ask = page.getByRole('dialog', { name: 'Delete this conversation?' })
    await askToDelete()
    await ask.getByRole('button', { name: 'Delete conversation' }).click()
    await expect(ask.getByRole('alert')).toHaveText(
      'This chat has a workflow that is still running. Stop it first.',
    )
    await shots(page, 'workflow-keeps-its-chat')

    await ask.getByRole('button', { name: 'Open conversation' }).click()
    await expect(ask).toBeHidden()
    await card.getByRole('button', { name: 'Stop' }).click()
    await expect(card).toContainText('stopped', { timeout: 20_000 })
    // The agent reads how the workflow ended. When that turn is over the chat can go.
    await expect(chat.locator('.pv-teammate')).toContainText('Workflow · stopped', { timeout: 20_000 })
    await chat.getByRole('button', { name: 'Stop run' }).click()
    await expect(chat.getByRole('button', { name: 'Stop run' })).toHaveCount(0, { timeout: 10_000 })
    await askToDelete()
    await ask.getByRole('button', { name: 'Delete conversation' }).click()
    await expect(ask).toBeHidden()
    await expect(rows).toHaveCount(1)
  } finally {
    await polvo.stop()
  }
})

test('an agent that a running workflow needs is not deleted, and the dialog leads to its Stop', async ({ page }) => {
  test.setTimeout(60_000)
  const polvo = await startPolvo(4319, 2_000)
  try {
    await page.setViewportSize({ width: 1300, height: 900 })
    await signIn(page, polvo)
    await skipOnboarding(page)
    const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    const space = `${polvo.url}/api/v1/spaces/${spaces[0].id}`
    const headers = { Origin: polvo.url }
    const added = await page.request.post(`${space}/agents`, { headers, data: { name: 'Inter', role: 'Helps' } })
    expect(added.ok()).toBe(true)
    // A long task, which the scripted agent says back word by word: the step runs until Stop.
    const task = 'Check every state with care. '.repeat(40)
    const text = JSON.stringify({ steps: [{ id: 'build', type: 'agent_turn', with: { agent: 'inter', task } }] })
    const data = { root: 'workflows', path: 'solo.yaml', text }
    expect((await page.request.post(`${space}/file`, { headers, data })).ok()).toBe(true)
    await page.reload()

    // The run belongs to the main chat of Polvo, which is not the agent that goes.
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
    await chat.getByRole('textbox', { name: 'Message Polvo' }).fill('run workflow solo: The page')
    await chat.getByRole('button', { name: 'Send message' }).click()
    const card = chat.getByLabel('Workflow solo')
    await expect(card).toContainText('0 of 1 done', { timeout: 20_000 })

    await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: 'Settings' }).click()
    await page.getByRole('button', { name: 'Agents', exact: true }).click()
    await page.getByRole('button', { name: 'Inter', exact: true }).click()
    await page.getByRole('button', { name: 'Delete agent' }).click()
    const ask = page.getByRole('dialog', { name: 'Delete Inter?' })
    await ask.getByRole('button', { name: 'Delete agent' }).click()
    await expect(ask.getByRole('alert')).toHaveText(
      'Inter is needed by a workflow that is still running. Stop the workflow first.',
    )
    await shots(page, 'workflow-keeps-its-agent')

    await ask.getByRole('button', { name: 'Open conversation' }).click()
    await expect(ask).toBeHidden()
    await card.getByRole('button', { name: 'Stop' }).click()
    await expect(card).toContainText('stopped', { timeout: 20_000 })
  } finally {
    await polvo.stop()
  }
})

test('an agent at work is not deleted, and the refusal also reaches a dialog that was closed', async ({ page }) => {
  test.setTimeout(60_000)
  const polvo = await startPolvo(4320, 2_000)
  try {
    await page.setViewportSize({ width: 1300, height: 900 })
    await signIn(page, polvo)
    await skipOnboarding(page)
    const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    const space = `${polvo.url}/api/v1/spaces/${spaces[0].id}`
    const headers = { Origin: polvo.url }
    const added = await page.request.post(`${space}/agents`, { headers, data: { name: 'Inter', role: 'Helps' } })
    expect(added.ok()).toBe(true)
    await page.reload()

    // A long message, which the scripted agent says back word by word: the turn runs until Stop.
    await page.getByRole('button', { name: 'Idle Inter Helps' }).click()
    const chat = page.getByRole('region', { name: 'Chat with Inter' })
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
    await chat.getByRole('textbox', { name: 'Message Inter' }).fill('Check every state with care. '.repeat(40))
    await chat.getByRole('button', { name: 'Send message' }).click()
    await expect(chat.getByRole('button', { name: 'Stop' })).toBeVisible()

    await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: 'Settings' }).click()
    await page.getByRole('button', { name: 'Agents', exact: true }).click()
    await page.getByRole('button', { name: 'Inter', exact: true }).click()
    // The answer is held back, so that the dialog is closed before it comes.
    let answer = () => {}
    const held = new Promise<void>((resolve) => (answer = resolve))
    await page.route('**/agents/*', async (route) => {
      if (route.request().method() === 'DELETE') await held
      await route.continue()
    })
    await page.getByRole('button', { name: 'Delete agent' }).click()
    const ask = page.getByRole('dialog', { name: 'Delete Inter?' })
    await ask.getByRole('button', { name: 'Delete agent' }).click()
    await page.keyboard.press('Escape')
    await expect(ask).toBeHidden()
    answer()
    await expect(ask.getByRole('alert')).toHaveText('Inter is working. Delete it when it is done.')
    await shots(page, 'turn-keeps-its-agent')

    // Closed and asked again, it starts over.
    await ask.getByRole('button', { name: 'Cancel' }).click()
    await page.getByRole('button', { name: 'Delete agent' }).click()
    await expect(ask.getByRole('alert')).toHaveCount(0)
    await ask.getByRole('button', { name: 'Delete agent' }).click()
    await ask.getByRole('button', { name: 'Open conversation' }).click()
    await expect(ask).toBeHidden()
    await chat.getByRole('button', { name: 'Stop' }).click()
    await expect(chat.getByRole('button', { name: 'Stop' })).toHaveCount(0, { timeout: 20_000 })
  } finally {
    await polvo.stop()
  }
})
