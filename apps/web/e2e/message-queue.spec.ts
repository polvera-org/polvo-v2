import { expect, request, test, type Page } from '@playwright/test'
import { PASSWORD, shots, signIn, skipOnboarding, startPolvo } from './polvo'

test('messages sent while the agent works wait above the composer', async ({ page }) => {
  // Ten turns of the scripted agent.
  test.setTimeout(90_000)
  const polvo = await startPolvo(4260, 300, '--dev-space', 's1')
  try {
    await page.setViewportSize({ width: 1440, height: 900 })
    await signIn(page, polvo)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const transcript = chat.getByRole('log', { name: 'Conversation' })
    const stop = chat.getByRole('button', { name: 'Stop run' })
    const queue = chat.getByRole('region', { name: 'Queued messages' })
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })

    await composer.fill('First')
    await composer.press('Enter')
    await expect(stop).toBeVisible({ timeout: 5_000 })

    // Enter queues while the agent works; so does the button.
    await composer.fill('Second')
    await composer.press('Enter')
    await expect(composer).toHaveValue('')
    await composer.fill('Never mind')
    await composer.press('Enter')
    const chooser = page.waitForEvent('filechooser')
    await chat.getByRole('button', { name: 'Attach files' }).click()
    await (await chooser).setFiles([{ name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('n') }])
    await composer.fill('Third')
    await chat.getByRole('button', { name: 'Queue message' }).click()
    await expect(queue.getByRole('listitem')).toHaveText(['Second', 'Never mind', 'Third1 file'])
    await expect(queue.locator('.pv-queue-caption')).toHaveText('Queued · sends when polvo is done')
    await expect(chat.locator('form').getByRole('listitem')).toHaveCount(0)
    await shots(page, 'message-queue')
    await queue.getByRole('button', { name: 'Remove queued message: Never mind' }).click()

    await expect(queue.getByRole('listitem')).toHaveText(['Second', 'Third1 file'])

    // The end of the reply sends all that waits as one message, which gets one reply.
    await expect(transcript.getByText('Acknowledged: First')).toBeVisible({ timeout: 20_000 })
    const both = chat.locator('.pv-content-bubble').filter({ hasText: 'Second' })
    await expect(both).toContainText('Third', { timeout: 20_000 })
    await expect(both.getByRole('listitem')).toHaveText('notes.txt')
    await expect(queue).toHaveCount(0)
    await expect(transcript.getByText(/Acknowledged: Second/)).toBeVisible({ timeout: 20_000 })
    await expect(transcript.getByText('Never mind')).toHaveCount(0)
    await expect(chat.locator('.pv-content-bubble')).toHaveCount(2)
    await expect(stop).toHaveCount(0, { timeout: 20_000 })

    // Stop keeps the queue but does not send it; Edit takes a message back into the composer,
    // with its file, which is in the chat's folder already.
    await composer.fill('Fourth')
    await composer.press('Enter')
    await expect(stop).toBeVisible({ timeout: 5_000 })
    const fifth = page.waitForEvent('filechooser')
    await chat.getByRole('button', { name: 'Attach files' }).click()
    await (await fifth).setFiles([{ name: 'fifth.txt', mimeType: 'text/plain', buffer: Buffer.from('5') }])
    await composer.fill('Fifth')
    await composer.press('Enter')
    await expect(queue.getByRole('listitem')).toHaveText(['Fifth1 file'])
    await stop.click()
    await expect(queue.getByText('Queue paused')).toBeVisible({ timeout: 10_000 })
    await shots(page, 'message-queue-paused')
    await expect(transcript.getByText('Fifth', { exact: true })).toHaveCount(0)
    await composer.fill('and a half')
    await queue.getByRole('button', { name: 'Edit queued message: Fifth' }).click()
    await expect(composer).toHaveValue('Fifth\n\nand a half')
    await expect(chat.locator('form').getByRole('listitem')).toHaveText('fifth.txt')
    await expect(queue).toHaveCount(0)
    await composer.press('Enter')
    const edited = chat.locator('.pv-content-bubble').filter({ hasText: 'and a half' })
    await expect(edited.getByRole('listitem')).toHaveText('fifth.txt')
    await expect(transcript.getByText(/Acknowledged: Fifth/)).toBeVisible({ timeout: 20_000 })
    await expect(stop).toHaveCount(0, { timeout: 20_000 })

    // A paused queue goes when the user sends it.
    await composer.fill('Stopped')
    await composer.press('Enter')
    await expect(stop).toBeVisible({ timeout: 5_000 })
    await composer.fill('Kept')
    await composer.press('Enter')
    await expect(queue.getByRole('listitem')).toHaveText(['Kept'])
    await stop.click()
    await queue.getByRole('button', { name: 'Send next' }).click()
    await expect(transcript.getByText('Acknowledged: Kept')).toBeVisible({ timeout: 20_000 })
    await expect(queue).toHaveCount(0)
    await expect(stop).toHaveCount(0, { timeout: 20_000 })

    // Send now stops the agent and sends the whole queue as one message.
    await composer.fill('Sixth')
    await composer.press('Enter')
    await expect(stop).toBeVisible({ timeout: 5_000 })
    // The file is of the first of the two: its link ends up between their texts.
    const files = page.waitForEvent('filechooser')
    await chat.getByRole('button', { name: 'Attach files' }).click()
    await (await files).setFiles([{ name: 'plan.txt', mimeType: 'text/plain', buffer: Buffer.from('p') }])
    await composer.fill('Seventh')
    await composer.press('Enter')
    await composer.fill('Eighth')
    await composer.press('Enter')
    await expect(queue.getByRole('listitem')).toHaveText(['Seventh1 file', 'Eighth'])
    await expect(chat.getByText(/Enter to queue · (⌘|Ctrl \+) Enter to send all now/)).toBeVisible()
    // The newest message stays in view when the queue appears.
    const scrolled = chat.locator('.pv-content-scroll')
    await expect
      .poll(() => scrolled.evaluate((box) => box.scrollHeight - box.scrollTop - box.clientHeight))
      .toBeLessThan(24)
    await shots(page, 'message-queue-send-now')
    await queue.getByRole('button', { name: 'Send all queued messages now' }).click()
    const merged = chat.locator('.pv-content-bubble').filter({ hasText: 'Seventh' })
    await expect(merged).toContainText('Eighth', { timeout: 10_000 })
    await expect(merged.getByRole('listitem')).toHaveText('plan.txt')
    await expect(queue).toHaveCount(0)
    await expect(transcript.getByText('Acknowledged: Sixth')).toHaveCount(0)
    await expect(transcript.getByText(/Acknowledged: Seventh/)).toBeVisible({ timeout: 20_000 })
    await expect(stop).toHaveCount(0, { timeout: 20_000 })

    // Cmd or Ctrl + Enter does the same with what is written.
    await composer.fill('Ninth')
    await composer.press('Enter')
    await expect(stop).toBeVisible({ timeout: 5_000 })
    await composer.fill('Tenth')
    await composer.press('ControlOrMeta+Enter')
    await expect(transcript.getByText('Acknowledged: Tenth')).toBeVisible({ timeout: 20_000 })
    await expect(transcript.getByText('Acknowledged: Ninth')).toHaveCount(0)
    await expect(queue).toHaveCount(0)
    await expect(stop).toHaveCount(0, { timeout: 20_000 })

    // A second Enter while the message is on its way neither sends nor queues it again.
    await composer.fill('Eleventh')
    await composer.evaluate((box) => {
      const enter = () => box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
      enter()
      setTimeout(enter, 0)
    })
    // Checked once, not retried: a copy would sit in the queue at least until the reply ends.
    await page.waitForTimeout(100)
    expect(await queue.count()).toBe(0)
    await expect(transcript.getByText('Acknowledged: Eleventh')).toBeVisible({ timeout: 20_000 })
    await expect(stop).toHaveCount(0, { timeout: 20_000 })
    const sent = await chat.locator('.pv-content-bubble').allTextContents()
    expect(sent.filter((text) => text === 'Eleventh')).toHaveLength(1)
    await expect(chat.getByRole('alert')).toHaveCount(0)
  } finally {
    await polvo.stop()
  }
})

/** The chat as the server has it, asked with the login of the page. */
async function chatOnServer(page: Page, url: string) {
  const api = page.context().request
  const { spaces } = await (await api.get(`${url}/api/v1/spaces`)).json()
  const thread = `${url}/api/v1/spaces/${spaces[0].id}/threads/${spaces[0].threads[0].id}`
  return async () => (await api.get(thread)).json()
}

test('queued messages are on the server: a reload keeps them, and they are sent with the page closed', async ({
  page,
}) => {
  const polvo = await startPolvo(4261, 1_200, '--dev-space', 's1')
  try {
    await page.setViewportSize({ width: 390, height: 844 })
    await signIn(page, polvo)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const queue = chat.getByRole('region', { name: 'Queued messages' })
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })

    await composer.fill('First')
    await chat.getByRole('button', { name: 'Send message' }).click()
    await expect(chat.getByRole('button', { name: 'Stop run' })).toBeVisible({ timeout: 5_000 })
    for (const text of ['Second', 'Third']) {
      await composer.fill(text)
      await chat.getByRole('button', { name: 'Queue message' }).click()
      await expect(queue.getByRole('listitem').last()).toHaveText(text)
    }

    await page.reload()
    await expect(queue.getByRole('listitem')).toHaveText(['Second', 'Third'], { timeout: 10_000 })
    await shots(page, 'message-queue-after-reload')

    // No page is open when the agent is done: the server sends them.
    const read = await chatOnServer(page, polvo.url)
    const context = page.context()
    await page.close()
    await expect
      .poll(async () => (await read()).messages.map((message: { text: string }) => message.text), {
        timeout: 25_000,
      })
      .toContain('Second\n\nThird')
    expect((await read()).queued).toEqual([])

    const later = await context.newPage()
    await later.goto(polvo.url)
    const reopened = later.getByRole('region', { name: 'Chat with Polvo' })
    await expect(reopened.locator('.pv-content-bubble').filter({ hasText: 'Second' })).toContainText('Third', {
      timeout: 10_000,
    })
    await expect(reopened.getByRole('region', { name: 'Queued messages' })).toHaveCount(0)
    await expect(reopened.getByText(/Acknowledged: Second/)).toBeVisible({ timeout: 25_000 })
  } finally {
    await polvo.stop()
  }
})

test('a queued message taken back to edit is still in the composer after the page is loaded again', async ({
  page,
}) => {
  const polvo = await startPolvo(4262, 3_000, '--dev-space', 's1')
  try {
    await page.setViewportSize({ width: 390, height: 844 })
    await signIn(page, polvo)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const queue = chat.getByRole('region', { name: 'Queued messages' })
    const drafts = () =>
      page.evaluate(() => Object.keys(localStorage).filter((key) => key.startsWith('polvo:chat-draft')).length)
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })

    await composer.fill('First')
    await chat.getByRole('button', { name: 'Send message' }).click()
    await expect(chat.getByRole('button', { name: 'Stop run' })).toBeVisible({ timeout: 5_000 })
    expect(await drafts()).toBe(0)
    const chooser = page.waitForEvent('filechooser')
    await chat.getByRole('button', { name: 'Attach files' }).click()
    await (await chooser).setFiles([{ name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('n') }])
    await composer.fill('Second')
    await chat.getByRole('button', { name: 'Queue message' }).click()
    await expect(queue.getByRole('listitem')).toHaveText(['Second1 file'])

    // Edit takes the message off the server. From then on it is only in this browser, which
    // keeps it: a phone may drop the tab while the owner looks at another app.
    await queue.getByRole('button', { name: 'Edit queued message: Second' }).click()
    await expect(queue).toHaveCount(0)
    await expect(composer).toHaveValue('Second')
    await page.reload()
    await expect(composer).toHaveValue('Second', { timeout: 10_000 })
    await expect(chat.locator('form').getByRole('listitem')).toHaveText('notes.txt')
    await expect(queue).toHaveCount(0)

    // Sent with its file, it leaves nothing behind in the browser.
    await composer.fill('Second, edited')
    await chat.getByRole('button', { name: 'Queue message' }).click()
    await expect(queue.getByRole('listitem')).toHaveText(['Second, edited1 file'])
    await expect(composer).toHaveValue('')
    expect(await drafts()).toBe(0)
  } finally {
    await polvo.stop()
  }
})

test('whoever signs in next on the same tab finds no unsent text and no files, however the session ended', async ({
  page,
}) => {
  const polvo = await startPolvo(4263, 40)
  try {
    await signIn(page, polvo)
    await skipOnboarding(page)
    // Loaded again, the page no longer holds the pairing code of the first run.
    await page.reload()
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const chips = chat.locator('form').getByRole('listitem')
    const password = page.getByLabel('Password', { exact: true })
    const drafts = () =>
      page.evaluate(() => Object.keys(localStorage).filter((key) => key.startsWith('polvo:chat-draft')).length)
    const writeSecret = async () => {
      await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
      const chooser = page.waitForEvent('filechooser')
      await chat.getByRole('button', { name: 'Attach files' }).click()
      await (await chooser).setFiles([{ name: 'secret.txt', mimeType: 'text/plain', buffer: Buffer.from('s') }])
      await composer.fill('Secret of the last person')
      await expect(chips).toHaveText('secret.txt')
      await expect.poll(drafts).toBeGreaterThan(0)
    }
    const signInAgain = async () => {
      await expect(password).toBeVisible({ timeout: 10_000 })
      expect(await drafts()).toBe(0)
      await password.fill(PASSWORD)
      await page.getByRole('button', { name: 'Sign in' }).click()
      await expect(composer).toBeVisible({ timeout: 10_000 })
      await expect(composer).toHaveValue('')
      await expect(chips).toHaveCount(0)
    }

    // The session ends in the middle of one refresh: the server still answers the health check,
    // and then refuses the list of spaces.
    await writeSecret()
    const unauthorized = { v: 1, error: { code: 'unauthorized', message: 'Authentication required', retry: 'after_change' } }
    const spaces = /\/api\/v1\/spaces$/
    await page.route(spaces, (route) => route.fulfill({ status: 401, json: unauthorized }))
    // A new name of the space makes the page ask for everything again.
    await page.getByRole('button', { name: 'Settings', exact: true }).click()
    await page.getByRole('textbox', { name: 'Space name' }).fill('Renamed')
    await page.getByRole('button', { name: 'Save name' }).click()
    await expect(password).toBeVisible({ timeout: 10_000 })
    await page.unroute(spaces)
    await signInAgain()

    // The session ends in another browser, by a change of the password. The sign-out here is then
    // refused, and the health check finds that nobody is signed in.
    await writeSecret()
    const other = await request.newContext({ baseURL: polvo.url, extraHTTPHeaders: { Origin: polvo.url } })
    expect((await other.post('/api/v1/auth/sign-in', { data: { password: PASSWORD } })).status()).toBe(204)
    const change = { current_password: PASSWORD, new_password: PASSWORD }
    expect((await other.post('/api/v1/auth/password', { data: change })).status()).toBe(204)
    await other.dispose()
    await page.getByRole('button', { name: 'Settings', exact: true }).click()
    await page.getByRole('button', { name: 'Account', exact: true }).click()
    await page.getByRole('button', { name: 'Sign out' }).click()
    await signInAgain()
  } finally {
    await polvo.stop()
  }
})
