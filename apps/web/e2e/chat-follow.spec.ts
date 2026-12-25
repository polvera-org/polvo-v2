import { expect, test } from '@playwright/test'
import { shots, signIn, skipOnboarding, startPolvo } from './polvo'

const lines = (name: string) => `${name}\n\n${'A line\n\n'.repeat(30)}`

test('a chat follows an arriving reply only while the reader is at the end', async ({ page }) => {
  test.setTimeout(60_000)
  // A reply comes in three pieces, this far apart.
  const polvo = await startPolvo(4303, 800)
  try {
    await page.setViewportSize({ width: 1280, height: 800 })
    await signIn(page, polvo)
    await skipOnboarding(page)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const scroll = chat.locator('.pv-content-scroll')
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const newest = chat.getByRole('button', { name: 'Go to the newest message' })
    const below = () => scroll.evaluate((box) => box.scrollHeight - box.scrollTop - box.clientHeight)
    const frames = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
    const done = async (count: number) => {
      await expect(chat.getByText('Scripted reply complete.')).toHaveCount(count, { timeout: 15_000 })
      await expect(chat.getByRole('button', { name: 'Stop run' })).toHaveCount(0)
    }
    const send = async (text: string) => {
      await composer.fill(text)
      await composer.press('Enter')
    }

    await send(lines('First'))
    await done(1)

    // At the end, every piece of the reply is followed.
    await send(lines('Second'))
    for (const piece of ['Acknowledged: Second', 'Scripted reply complete.']) {
      await expect(chat.locator('[data-message]').last()).toContainText(piece, { timeout: 15_000 })
      await frames()
      expect(await below()).toBeLessThan(1)
    }
    await done(2)
    await expect(newest).toHaveCount(0)

    // Scrolled up while the reply arrives, the position stays to the pixel until the turn has ended.
    for (const [count, up] of [
      [3, (box: Element) => box.scrollHeight - box.clientHeight - 200],
      [4, () => 0],
    ] as const) {
      await send(lines(`Turn ${count}`))
      await expect(chat.locator('[data-message]').last()).toContainText('Acknowledged:', { timeout: 15_000 })
      await frames()
      const place = await scroll.evaluate((box, to) => (box.scrollTop = Number(to)), await scroll.evaluate(up))
      await done(count)
      await frames()
      expect(await scroll.evaluate((box) => box.scrollTop)).toBe(place)
      await expect(newest).toBeVisible()
    }
    await shots(page, 'chat-scrolled-up')
    await scroll.evaluate((box) => (box.scrollTop = 0))

    // By keyboard, the button leads to the newest message, which takes the focus.
    await newest.press('Enter')
    await expect(newest).toHaveCount(0)
    await expect(chat.locator('[data-message]').last()).toBeFocused()
    await expect.poll(below).toBeLessThan(1)

    // What the reader opens at the end stays where they pressed.
    await send('screenshots 2')
    await done(5)
    await expect.poll(below).toBeLessThan(1)
    const tools = chat.getByRole('button', { name: /read 2 files/ })
    const at = (await tools.boundingBox())!.y
    await tools.click()
    await frames()
    expect((await tools.boundingBox())!.y).toBe(at)
    await expect(newest).toBeVisible()
    await tools.click()
    await expect(newest).toHaveCount(0)

    // Their own message brings a reader who scrolled up to the end.
    await scroll.evaluate((box) => (box.scrollTop = 0))
    await expect(newest).toBeVisible()
    await send('Last')
    await expect(chat.locator('.pv-content-user').last()).toBeInViewport()
    await done(6)
    expect(await below()).toBeLessThan(1)
  } finally {
    await polvo.stop()
  }
})
