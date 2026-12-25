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

test('a send that fails again leaves a reader who scrolled up where they are', async ({ page }) => {
  const polvo = await startPolvo(4304, 800)
  try {
    await page.setViewportSize({ width: 1280, height: 800 })
    await signIn(page, polvo)
    await skipOnboarding(page)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const scroll = chat.locator('.pv-content-scroll')
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const stop = chat.getByRole('button', { name: 'Stop run' })
    const queue = chat.getByRole('region', { name: 'Queued messages' })

    // A long chat with a message that waits in a paused queue.
    await composer.fill(lines('First'))
    await composer.press('Enter')
    await expect(chat.getByText('Scripted reply complete.')).toHaveCount(1, { timeout: 15_000 })
    await expect(stop).toHaveCount(0)
    await composer.fill('Second')
    await composer.press('Enter')
    await expect(stop).toBeVisible()
    await composer.fill('Kept')
    await composer.press('Enter')
    await expect(queue.getByRole('listitem')).toHaveText(['Kept'])
    await stop.click()
    await expect(queue.getByText('Queue paused')).toBeVisible()

    // With the connection down, the second failure is like the first: the reader stays.
    await page.route(/\/(commands|queue\/send)$/, (route) =>
      route.request().method() === 'POST' ? route.abort() : route.continue(),
    )
    for (const press of [
      () => composer.press('Enter'),
      () => queue.getByRole('button', { name: 'Send now', exact: true }).click(),
    ]) {
      const fail = async () => {
        const failed = page.waitForEvent('requestfailed')
        await press()
        await failed
        await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
      }
      await composer.fill('Unsent')
      await fail()
      const place = await scroll.evaluate((box) => (box.scrollTop = box.scrollHeight - box.clientHeight - 400))
      await expect(chat.getByRole('button', { name: 'Go to the newest message' })).toBeVisible()
      await fail()
      expect(await scroll.evaluate((box) => box.scrollTop)).toBe(place)
    }
  } finally {
    await polvo.stop()
  }
})

test('a small scroll up is not undone when more of a reply arrives', async ({ page }) => {
  const polvo = await startPolvo(4305, 40)
  try {
    await page.setViewportSize({ width: 1280, height: 800 })
    await signIn(page, polvo)
    await skipOnboarding(page)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const scroll = chat.locator('.pv-content-scroll')
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const frames = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
    await composer.fill(lines('First'))
    await composer.press('Enter')
    await expect(chat.getByText('Scripted reply complete.')).toHaveCount(1, { timeout: 15_000 })
    await expect(chat.getByRole('button', { name: 'Stop run' })).toHaveCount(0)
    await frames()

    // A nudge: less than what still counts as the end for a reader who comes back to it.
    const place = await scroll.evaluate((box) => (box.scrollTop -= 10))
    await frames()
    // The next piece of a reply, without the race of a real one against the nudge.
    await chat.locator('[data-message]').last().evaluate((message) => {
      const piece = document.createElement('p')
      piece.textContent = 'More of the reply.'
      message.append(piece)
    })
    await frames()
    expect(await scroll.evaluate((box) => box.scrollTop)).toBe(place)
  } finally {
    await polvo.stop()
  }
})
