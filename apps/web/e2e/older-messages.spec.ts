import { expect, test } from '@playwright/test'
import { shots, signIn, startPolvo } from './polvo'

test('a chat opens with its last messages and loads older ones at the top', async ({ page }) => {
  const polvo = await startPolvo(4298, 0, '--dev-space', 's1')
  try {
    await signIn(page, polvo)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const transcript = chat.getByRole('log', { name: 'Conversation' })
    const scroll = chat.locator('.pv-content-scroll')
    const sent = chat.locator('.pv-content-bubble')
    const row = chat.locator('.pv-older')
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })

    // 16 messages and 16 replies, each a few lines high.
    const notes = Array.from({ length: 16 }, (_, i) => `Note ${i + 1}\nwith\nsome\nlines`)
    for (const note of notes) {
      await composer.fill(note)
      await composer.press('Enter')
      await expect(transcript.getByText(`Acknowledged: ${note.split('\n')[0]}`)).toBeVisible({ timeout: 20_000 })
      await expect(chat.getByRole('button', { name: 'Stop run' })).toHaveCount(0, { timeout: 20_000 })
    }

    // The first load of older messages fails.
    let fail = true
    let held = Promise.resolve()
    await page.route('**/threads/*?before=*', async (route) => {
      await held
      await (fail ? route.abort() : route.continue())
    })
    await page.reload()
    await expect(chat).toHaveAttribute('data-status', 'connected', { timeout: 10_000 })
    await expect(sent.last()).toContainText('Note 16')
    await expect(sent.last()).toBeInViewport()
    await expect(sent).toHaveCount(5)

    await scroll.evaluate((box) => (box.scrollTop = 0))
    await expect(row).toContainText('Older messages did not load')
    await shots(page, 'older-messages-failed')

    // What the reader looks at stays where it is when the older messages come in above it.
    await expect(sent.first()).toContainText('Note 12')
    const place = (await sent.first().boundingBox())!.y
    // By keyboard, the focus stays with the row while it loads, and comes back to the button when it fails again.
    const again = row.getByRole('button', { name: 'Try again' })
    let arrive = () => {}
    held = new Promise<void>((resolve) => (arrive = resolve))
    await again.press('Enter')
    await expect(row.getByText('Loading older messages…')).toBeFocused()
    await expect(row.getByText('Loading older messages…')).toHaveCSS('outline-style', 'none')
    arrive()
    await expect(again).toBeFocused()
    fail = false
    await again.press('Enter')
    await expect(sent).toHaveCount(10)
    await expect(sent.nth(5)).toContainText('Note 12')
    expect(Math.abs((await sent.nth(5).boundingBox())!.y - place)).toBeLessThan(2)
    // Then it is with the first message that begins in sight, so that Tab goes on from where the reader is.
    const focused = chat.locator('[data-message]:focus')
    await expect(focused).toBeInViewport({ ratio: 1 })
    expect((await focused.boundingBox())!.y).toBeLessThan(place + 1)

    // To the very top: every message once, in order, and nothing more to load.
    await expect(async () => {
      await scroll.evaluate((box) => (box.scrollTop = 0))
      await expect(sent).toHaveCount(16, { timeout: 1_000 })
    }).toPass({ timeout: 15_000 })
    await expect(sent).toHaveText(notes.map((_, i) => new RegExp(`^Note ${i + 1}\\s`)))
    await expect(row).toHaveCount(0)

    // A new message still brings the reader to the end.
    await composer.fill('Note 17')
    await composer.press('Enter')
    await expect(transcript.getByText('Acknowledged: Note 17')).toBeInViewport({ timeout: 20_000 })
    await expect(sent).toHaveCount(17)
  } finally {
    await polvo.stop()
  }
})
