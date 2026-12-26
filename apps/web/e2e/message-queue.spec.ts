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
    await expect(queue.getByRole('listitem')).toHaveText(['Second', 'Never mind', 'Third1'])
    await expect(queue.getByRole('img', { name: '1 file' })).toBeVisible()
    await expect(queue.locator('.pv-queue-caption')).toHaveText(
      '3 queued · sent as one message when polvo is ready',
    )
    await expect(chat.locator('form').getByRole('listitem')).toHaveCount(0)
    // The last one is open; the ones before it are one line each, which a press opens.
    const collapsed = queue.getByRole('button', { expanded: false })
    const open = queue.locator('.pv-queue-text[data-open]')
    await expect(collapsed).toHaveText(['Second', 'Never mind'])
    await expect(open).toHaveText('Third')
    await shots(page, 'message-queue')
    await composer.fill('Typed meanwhile')
    await collapsed.filter({ hasText: 'Second' }).click()
    await expect(open).toHaveText('Second')
    await expect(collapsed).toHaveText(['Never mind', 'Third'])
    // The press took neither the focus nor the text from the message box.
    await expect(composer).toBeFocused()
    await expect(composer).toHaveValue('Typed meanwhile')
    // By keyboard too, and the focus goes with the row that opened.
    await collapsed.filter({ hasText: 'Never mind' }).focus()
    await page.keyboard.press('Enter')
    await expect(open).toHaveText('Never mind')
    await expect(open).toBeFocused()
    await composer.fill('')
    await queue.getByRole('button', { name: 'Remove queued message: Never mind' }).click()

    await expect(queue.getByRole('listitem')).toHaveText(['Second', 'Third1'])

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
    await expect(queue.getByRole('listitem')).toHaveText(['Fifth1'])
    await expect(queue.locator('.pv-queue-caption')).toHaveText('Queued · sends when polvo is ready')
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
    await queue.getByRole('button', { name: 'Send now', exact: true }).click()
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
    await expect(queue.getByRole('listitem')).toHaveText(['Seventh1', 'Eighth'])
    await expect(chat.getByText(/Enter to queue · (⌘|Ctrl \+) Enter to send all now/)).toBeVisible()
    // The newest message stays in view when the queue appears.
    const scrolled = chat.locator('.pv-content-scroll')
    await expect
      .poll(() => scrolled.evaluate((box) => box.scrollHeight - box.scrollTop - box.clientHeight))
      .toBeLessThan(24)
    await shots(page, 'message-queue-send-now')
    await queue.getByRole('button', { name: 'Send all 2 queued messages now' }).click()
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

test('two and five queued messages on a phone: the open row and Send now stay in view, and a press there leaves the message box alone', async ({
  page,
}) => {
  // The agent works until the test is over.
  const polvo = await startPolvo(4263, 120_000, '--dev-space', 's1')
  try {
    await page.setViewportSize({ width: 390, height: 844 })
    await signIn(page, polvo)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const queue = chat.getByRole('region', { name: 'Queued messages' })
    const rows = queue.getByRole('listitem')
    const list = queue.getByRole('list')
    const open = queue.locator('.pv-queue-text[data-open]')
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
    /** Whether the open row and Send now are whole inside the list, and how far the list scrolls. */
    const seen = () =>
      queue.evaluate((box) => {
        const rows = box.querySelector('ul')!
        const inside = (el: Element) => {
          const { top, bottom } = el.getBoundingClientRect()
          const frame = rows.getBoundingClientRect()
          return top >= frame.top - 0.5 && bottom <= frame.bottom + 0.5
        }
        return {
          openRow: inside(box.querySelector('.pv-queue-text[data-open]')!.closest('li')!),
          sendNow: inside(box.querySelector('.pv-queue-send')!),
          scrolls: rows.scrollHeight > rows.clientHeight,
          sideways: rows.scrollWidth - rows.clientWidth,
        }
      })

    await composer.fill('First')
    await composer.press('Enter')
    await expect(chat.getByRole('button', { name: 'Stop run' })).toBeVisible({ timeout: 5_000 })
    const long = 'long'.repeat(150)
    for (const text of ['Second', long]) {
      await composer.fill(text)
      await composer.press('Enter')
      await expect(rows.last()).toHaveText(text)
    }

    // Two: both are whole in view and no end of the list fades. The open one has Send now, and
    // its last line fades, because more of it is below.
    await expect(rows).toHaveCount(2)
    await expect(list).not.toHaveAttribute('data-hidden')
    expect(await seen()).toEqual({ openRow: true, sendNow: true, scrolls: false, sideways: 0 })
    await expect(rows.last().getByRole('button', { name: 'Send all 2 queued messages now' })).toBeVisible()
    await expect(open).toHaveAttribute('data-hidden', 'below')
    // A text that scrolls is a stop of the Tab key, with a name; one that is whole is not.
    await expect(queue.getByRole('group', { name: 'Queued message' })).toHaveAttribute('tabindex', '0')
    await queue.getByRole('button', { expanded: false, name: 'Second' }).click()
    await expect(open).toHaveText('Second')
    await expect(open).toHaveAttribute('tabindex', '-1')
    await expect(open).not.toHaveAttribute('data-hidden')
    await expect(rows.first().getByRole('button', { name: 'Send all 2 queued messages now' })).toBeVisible()

    // A press on the open text takes neither the focus nor the next keys from the message box.
    await composer.fill('Third')
    await open.click()
    await expect(composer).toBeFocused()
    await page.keyboard.type(', typed on')
    await expect(composer).toHaveValue('Third, typed on')

    // Five: the list scrolls. The newest is open, whole in view with Send now, and the rows
    // hidden above it fade.
    for (const text of ['Third, typed on', 'Fourth', 'Fifth']) {
      await composer.fill(text)
      await composer.press('Enter')
      await expect(rows.last()).toHaveText(text)
    }
    await expect(rows).toHaveCount(5)
    await expect(open).toHaveText('Fifth')
    await expect(list).toHaveAttribute('data-hidden', 'above')
    expect(await seen()).toEqual({ openRow: true, sendNow: true, scrolls: true, sideways: 0 })
    await shots(page, 'message-queue-five')
    // The first one opened: Send now goes with it, and the rows below it fade.
    await list.evaluate((rows) => (rows.scrollTop = 0))
    await queue.getByRole('button', { expanded: false, name: 'Second' }).click()
    await expect(open).toHaveText('Second')
    await expect(rows.first().getByRole('button', { name: 'Send all 5 queued messages now' })).toBeVisible()
    await expect(list).toHaveAttribute('data-hidden', 'below')
    expect(await seen()).toEqual({ openRow: true, sendNow: true, scrolls: true, sideways: 0 })
    // The long one in the middle: it comes into view, clear of both ends.
    await queue.getByRole('button', { expanded: false, name: long }).click()
    await expect(open).toHaveText(long)
    expect(await seen()).toEqual({ openRow: true, sendNow: true, scrolls: true, sideways: 0 })
    // A long message names its buttons by its start.
    await expect(queue.getByRole('button', { name: `Edit queued message: ${long.slice(0, 80)}…` })).toBeVisible()

    // A message of files alone has a name too.
    const chooser = page.waitForEvent('filechooser')
    await chat.getByRole('button', { name: 'Attach files' }).click()
    await (await chooser).setFiles([{ name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('n') }])
    await chat.getByRole('button', { name: 'Queue message' }).click()
    await expect(rows).toHaveCount(6)
    await expect(open).toHaveText('Files only')
    await expect(queue.getByRole('button', { name: 'Edit queued message: Files only' })).toBeVisible()
    await expect(queue.getByRole('button', { name: 'Remove queued message: Files only' })).toBeVisible()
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
    // A message of one long word, which no line can break at a space.
    const long = 'long'.repeat(150)
    for (const text of ['Second', 'Third', long]) {
      await composer.fill(text)
      await chat.getByRole('button', { name: 'Queue message' }).click()
      await expect(queue.getByRole('listitem').last()).toHaveText(text)
    }

    await page.reload()
    await expect(queue.getByRole('listitem')).toHaveText(['Second', 'Third', long], { timeout: 10_000 })
    await shots(page, 'message-queue-after-reload')

    // The long one wraps and scrolls up and down inside its three lines; nothing scrolls sideways,
    // and every button is in view, at a size a finger can press.
    const sizes = () =>
      queue.evaluate((box) => {
        const text = box.querySelector('.pv-queue-text[data-open]')!
        const list = box.querySelector('ul')!
        return {
          sideways: Math.max(list.scrollWidth - list.clientWidth, text.scrollWidth - text.clientWidth),
          lines: text.clientHeight / parseFloat(getComputedStyle(text).lineHeight),
          hidden: text.scrollHeight - text.clientHeight,
          buttons: [...box.querySelectorAll('.pv-queue-actions button')].map((button) => {
            const { left, right, width, height } = button.getBoundingClientRect()
            return left >= 0 && right <= innerWidth && width >= 44 && height >= 44
          }),
        }
      })
    const seen = await sizes()
    expect(seen.sideways).toBe(0)
    expect(seen.lines).toBeGreaterThan(2.9)
    expect(seen.lines).toBeLessThan(3.5)
    expect(seen.hidden).toBeGreaterThan(0)
    // Edit and Remove of the three, and Send now of the last.
    expect(seen.buttons).toEqual(Array(7).fill(true))
    // A collapsed long one is a single cut line, with its buttons in view as well.
    await queue.getByRole('button', { expanded: false, name: 'Third' }).click()
    await expect(queue.locator('.pv-queue-text[data-open]')).toHaveText('Third')
    const cut = queue.getByRole('button', { expanded: false, name: long })
    expect((await cut.boundingBox())!.height).toBeLessThan(50)
    expect((await sizes()).buttons).toEqual(Array(7).fill(true))

    // No page is open when the agent is done: the server sends them.
    const read = await chatOnServer(page, polvo.url)
    const context = page.context()
    await page.close()
    await expect
      .poll(async () => (await read()).messages.map((message: { text: string }) => message.text), {
        timeout: 25_000,
      })
      .toContain(`Second\n\nThird\n\n${long}`)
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
    await expect(queue.getByRole('listitem')).toHaveText(['Second1'])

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
    await expect(queue.getByRole('listitem')).toHaveText(['Second, edited1'])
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
