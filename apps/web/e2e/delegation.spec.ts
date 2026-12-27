import { expect, test } from '@playwright/test'
import { shots, signIn, skipOnboarding, startPolvo } from './polvo'

test('work given to teammates shows in the turn that gave it, and their results come back', async ({ page }) => {
  // The scripted agent delegates each line "delegate to <agent>: <task>" of a message.
  const polvo = await startPolvo(4294, 400)
  try {
    await page.setViewportSize({ width: 1300, height: 900 })
    await signIn(page, polvo)
    await skipOnboarding(page)
    const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    for (const name of ['Ada', 'Vero']) {
      const added = await page.request.post(`${polvo.url}/api/v1/spaces/${spaces[0].id}/agents`, {
        headers: { Origin: polvo.url },
        data: { name, role: 'Helps' },
      })
      expect(added.ok()).toBe(true)
    }
    await page.reload()
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const card = chat.getByLabel('Delegated work')
    const working = chat.getByRole('status').filter({ hasText: 'working' })
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })

    await composer.fill('delegate to ada: Build the sign-in page\ndelegate to vero: Review the sign-in page')
    await chat.getByRole('button', { name: 'Send message' }).click()

    // One card in that turn, a row for each teammate, while they work.
    await expect(card).toHaveCount(1, { timeout: 10_000 })
    await expect(card.locator('.pv-delegation-step')).toHaveCount(2)
    await expect(card).toContainText('Ada')
    await expect(card).toContainText('Build the sign-in page')
    await expect(card).toContainText('Review the sign-in page')
    await expect(card.locator('[data-state="Working"]')).toHaveCount(2)
    await expect(working).toHaveText('2 teammates working · Ada, Vero')
    await shots(page, 'delegation-working')

    // Each result is the teammate's message and starts a turn of its own.
    await expect(card.locator('[data-state="Done"]')).toHaveCount(2, { timeout: 20_000 })
    await expect(working).toHaveCount(0)
    const results = chat.locator('.pv-teammate')
    await expect(results).toHaveCount(2, { timeout: 20_000 })
    await expect(results.first()).toContainText('· result')
    await expect(results.first()).toContainText('Acknowledged:')
    await expect(chat.getByText('Acknowledged: A teammate finished a task you delegated.')).toHaveCount(2, {
      timeout: 20_000,
    })
    await shots(page, 'delegation-results')

    // The card opens the teammate's chat, where the task is the main agent's message.
    await card.getByRole('button', { name: 'Open chat' }).first().click()
    const given = page.getByRole('region', { name: 'Chat with Ada' })
    await expect(given.locator('.pv-teammate')).toContainText('Polvo · task')
    await expect(given.locator('.pv-teammate')).toContainText('Build the sign-in page')

    // The sidebar lists the owner's chats with Ada, not the one Polvo started, and the open chat stays.
    const listed = page.getByRole('list', { name: 'Ada chats' })
    if (!(await listed.isVisible())) await page.getByRole('button', { name: 'Ada: show chats' }).click()
    await expect(listed.getByRole('listitem')).toHaveCount(1)
    await expect(listed).toContainText('Main chat')
    await expect(given.locator('.pv-teammate')).toContainText('Build the sign-in page')
    await shots(page, 'delegation-sidebar')

    // With no room for another pane the next chat takes the place of the one that the app opened before.
    await page.setViewportSize({ width: 1100, height: 700 })
    const panes = page.locator('.pw-pane')
    await card.getByRole('button', { name: 'Open chat' }).last().click()
    const next = page.getByRole('region', { name: 'Chat with Vero' })
    await expect(next).toBeVisible()
    await expect(given).toHaveCount(0)
    await expect(chat).toBeVisible()
    await expect(panes).toHaveCount(2)

    // A pane split by hand is left alone. So the chat gets a tab, and the keyboard goes there from the button that left.
    await panes.filter({ has: next }).getByRole('button', { name: 'Close pane' }).click()
    await page.getByRole('button', { name: 'Tab actions and groups' }).click()
    await page.getByRole('menuitem', { name: 'Split right' }).click()
    await card.getByRole('button', { name: 'Open chat' }).last().press('Enter')
    await expect(panes).toHaveCount(1)
    await expect(panes.getByRole('region', { name: 'Chat with Vero' })).toBeVisible()
    await expect.poll(() => panes.evaluate((pane) => pane.contains(document.activeElement))).toBe(true)
    await shots(page, 'delegation-new-tab')
  } finally {
    await polvo.stop()
  }
})

test('the main chat of an agent that only has a teammate\'s chat is a new one', async ({ page }) => {
  const polvo = await startPolvo(4295, 0)
  try {
    await page.setViewportSize({ width: 1300, height: 900 })
    await signIn(page, polvo)
    await skipOnboarding(page)
    const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    const space = `${polvo.url}/api/v1/spaces/${spaces[0].id}`
    const added = await page.request.post(`${space}/agents`, {
      headers: { Origin: polvo.url },
      data: { name: 'Vero', role: 'Helps' },
    })
    expect(added.ok()).toBe(true)
    await page.reload()
    const polvoChat = page.getByRole('region', { name: 'Chat with Polvo' })
    await expect(polvoChat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
    await polvoChat.getByRole('textbox', { name: 'Message Polvo' }).fill('delegate to vero: Vero task')
    await polvoChat.getByRole('button', { name: 'Send message' }).click()
    await expect(polvoChat.getByLabel('Delegated work').locator('[data-state="Done"]')).toHaveCount(1, {
      timeout: 20_000,
    })

    // The owner never opened Vero: the only chat Vero has is the one Polvo started.
    const listed = page.getByRole('list', { name: 'Vero chats' })
    if (!(await listed.isVisible())) await page.getByRole('button', { name: 'Vero: show chats' }).click()
    await listed.getByRole('button', { name: 'Main chat' }).click()
    const chat = page.getByRole('region', { name: 'Chat with Vero' })
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
    await expect(chat.locator('.pv-teammate')).toHaveCount(0)
    await expect(chat.getByText('Vero task')).toHaveCount(0)

    await chat.getByRole('textbox', { name: 'Message Vero' }).fill('Hello Vero')
    await chat.getByRole('button', { name: 'Send message' }).click()
    await expect(chat.getByText('Hello Vero').first()).toBeVisible({ timeout: 10_000 })

    // What the owner wrote is in a new chat "Main", and the teammate's chat has only its task.
    type Thread = { id: string; agent_id: string; title: string; delegated: boolean }
    const detail = await (await page.request.get(space)).json()
    const veros: Thread[] = detail.threads.filter((thread: Thread) => thread.agent_id.endsWith('vero'))
    expect(veros.map((thread) => [thread.title, thread.delegated]).sort()).toEqual([
      ['Main', false],
      ['Vero task', true],
    ])
    const roles = async (thread: Thread) => {
      const snapshot = await (await page.request.get(`${space}/threads/${thread.id}`)).json()
      return snapshot.messages.map((message: { role: string }) => message.role)
    }
    expect(await roles(veros.find((thread) => thread.delegated)!)).toEqual(['teammate', 'assistant'])
    expect(await roles(veros.find((thread) => !thread.delegated)!)).toContain('user')
  } finally {
    await polvo.stop()
  }
})
