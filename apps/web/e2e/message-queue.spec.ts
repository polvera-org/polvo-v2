import { expect, test } from '@playwright/test'
import { shots, signIn, startPolvo } from './polvo'

test('messages sent while the agent works wait above the composer', async ({ page }) => {
  const polvo = await startPolvo(4260, 220, '--dev-space', 's1')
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
    await expect(queue).toContainText('is done, with this chat open')
    await expect(chat.locator('form').getByRole('listitem')).toHaveCount(0)
    await shots(page, 'message-queue')
    await queue.getByRole('button', { name: 'Remove queued message: Never mind' }).click()

    // Each reply lets the next one go, in order.
    for (const text of ['First', 'Second', 'Third']) {
      await expect(transcript.getByText(`Acknowledged: ${text}`)).toBeVisible({ timeout: 20_000 })
    }
    await expect(queue).toHaveCount(0)
    await expect(transcript.getByText('Never mind')).toHaveCount(0)
    await expect(chat.locator('.pv-content-bubble').last().getByRole('listitem')).toHaveText('notes.txt')
    await expect(stop).toHaveCount(0, { timeout: 20_000 })

    // Stop keeps the queue but does not send it; Edit takes a message back into the composer.
    await composer.fill('Fourth')
    await composer.press('Enter')
    await expect(stop).toBeVisible({ timeout: 5_000 })
    await composer.fill('Fifth')
    await composer.press('Enter')
    await stop.click()
    await expect(queue.getByText('Queue paused')).toBeVisible({ timeout: 10_000 })
    await shots(page, 'message-queue-paused')
    await expect(transcript.getByText('Fifth', { exact: true })).toHaveCount(0)
    await queue.getByRole('button', { name: 'Edit queued message: Fifth' }).click()
    await expect(composer).toHaveValue('Fifth')
    await expect(queue).toHaveCount(0)
    await composer.fill('')

    // Send now stops the agent and sends the whole queue as one message.
    await composer.fill('Sixth')
    await composer.press('Enter')
    await expect(stop).toBeVisible({ timeout: 5_000 })
    await composer.fill('Seventh')
    await composer.press('Enter')
    const files = page.waitForEvent('filechooser')
    await chat.getByRole('button', { name: 'Attach files' }).click()
    await (await files).setFiles([{ name: 'plan.txt', mimeType: 'text/plain', buffer: Buffer.from('p') }])
    await composer.fill('Eighth')
    await composer.press('Enter')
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
    await expect(transcript.getByText('Acknowledged: Seventh')).toBeVisible({ timeout: 20_000 })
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
