import { rmSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { shots, signIn, startPolvo } from './polvo'

test('the pictures an agent looks at show in the chat, open large, and stay after a reload', async ({
  browser,
  page,
}) => {
  const polvo = await startPolvo(4271, 40, '--dev-space', 's1')
  try {
    await page.setViewportSize({ width: 1440, height: 900 })
    await signIn(page, polvo)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await chat.getByRole('textbox', { name: 'Message Polvo' }).fill('screenshots 5')
    await chat.getByRole('button', { name: 'Send message' }).click()

    const gallery = chat.getByRole('list', { name: 'Pictures the agent looked at' })
    const pictures = gallery.locator('img')
    const line = chat.locator('.pv-tool', { hasText: 'read 5 files' })
    await expect(pictures).toHaveCount(5)
    await expect(line).toHaveAttribute('aria-expanded', 'false')
    for (const picture of await pictures.all()) await expect(picture).not.toHaveJSProperty('naturalWidth', 0)
    const boxes = await Promise.all((await gallery.getByRole('button').all()).map((button) => button.boundingBox()))
    expect(new Set(boxes.map((box) => Math.round(box!.height))).size).toBe(1)
    expect(new Set(boxes.map((box) => Math.round(box!.width))).size).toBe(2)
    await shots(page, 'tool-pictures')

    // The line opens as before, and shows no picture twice.
    await line.click()
    await expect(chat.locator('.pv-tool', { hasText: 'Reading shot-2.png' })).toBeVisible()
    await expect(chat.locator('.pv-tool-images')).toHaveCount(1)
    await line.click()

    const large = (name: string) => page.getByRole('dialog', { name })
    await gallery.getByRole('button', { name: 'Open shot-2.png' }).click()
    await expect(large('shot-2.png')).toContainText('2 of 5')
    await shots(page, 'tool-pictures-open')
    await page.keyboard.press('ArrowRight')
    await expect(large('shot-3.png')).toBeVisible()
    await page.getByRole('button', { name: 'Next picture' }).click()
    await page.getByRole('button', { name: 'Next picture' }).click()
    await page.getByRole('button', { name: 'Next picture' }).click()
    await expect(large('shot-1.png')).toBeVisible()
    await page.getByRole('button', { name: 'Previous picture' }).click()
    await expect(large('shot-5.png')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.getByRole('dialog')).toHaveCount(0)
    await expect(gallery.getByRole('button', { name: 'Open shot-2.png' })).toBeFocused()

    // Pictures that failed to load while the network was away come back with it.
    await page.route('**/tool-images/**', (route) => route.abort())
    await page.reload()
    await expect(page.locator('.pv-tool', { hasText: 'read 5 files' })).toBeVisible()
    await expect(pictures).toHaveCount(0)
    await page.unroute('**/tool-images/**')
    await page.evaluate(() => window.dispatchEvent(new Event('online')))
    await expect(pictures).toHaveCount(5)
    await expect(pictures.first()).toHaveJSProperty('naturalWidth', 48)

    // Without the files the line stays, with no broken picture, in a browser that has not kept them.
    rmSync(join(polvo.dataDir, 'tool-images'), { recursive: true })
    const other = await browser.newContext({ storageState: await page.context().storageState() })
    const later = await other.newPage()
    await later.goto(page.url())
    await expect(later.locator('.pv-tool', { hasText: 'read 5 files' })).toBeVisible()
    await expect(later.locator('.pv-tool-images')).toHaveCount(0)
    await other.close()
  } finally {
    await polvo.stop()
  }
})
