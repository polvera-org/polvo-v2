import { rmSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { shots, signIn, startPolvo } from './polvo'

test('attached pictures show as thumbnails before and after sending, and open larger', async ({ browser, page }) => {
  const polvo = await startPolvo(4270, 40, '--dev-space', 's1')
  try {
    await page.setViewportSize({ width: 1440, height: 900 })
    await signIn(page, polvo)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    // A real picture: a sunset of two colours.
    const png = Buffer.from(
      await page.evaluate(() => {
        const canvas = document.createElement('canvas')
        canvas.width = 320
        canvas.height = 200
        const draw = canvas.getContext('2d')!
        draw.fillStyle = '#f2994a'
        draw.fillRect(0, 0, 320, 200)
        draw.fillStyle = '#2f80ed'
        draw.fillRect(0, 120, 320, 80)
        return canvas.toDataURL('image/png').split(',')[1]
      }),
      'base64',
    )
    const chooser = page.waitForEvent('filechooser')
    await chat.getByRole('button', { name: 'Attach files' }).click()
    await (
      await chooser
    ).setFiles([
      { name: 'sunset.png', mimeType: 'image/png', buffer: png },
      { name: 'beach.png', mimeType: 'image/png', buffer: png },
      { name: 'notes.pdf', mimeType: 'application/pdf', buffer: Buffer.from('pdf') },
    ])
    const waiting = chat.locator('form')
    await expect(waiting.locator('img[alt="sunset.png"]')).toHaveJSProperty('naturalWidth', 320)
    await expect(waiting.locator('img[alt="beach.png"]')).toHaveJSProperty('naturalWidth', 320)
    await expect(waiting.getByRole('listitem').filter({ hasText: 'notes.pdf' })).toBeVisible()
    await chat.getByRole('textbox', { name: 'Message Polvo' }).fill('Which one?')
    await shots(page, 'pictures-composer')

    // The large picture goes to the next one, and round.
    await waiting.getByRole('button', { name: 'Open sunset.png' }).click()
    await expect(page.getByRole('dialog', { name: 'sunset.png' })).toContainText('1 of 2')
    await page.getByRole('button', { name: 'Next picture' }).click()
    await expect(page.getByRole('dialog', { name: 'beach.png' })).toContainText('2 of 2')
    await page.keyboard.press('ArrowRight')
    await expect(page.getByRole('dialog', { name: 'sunset.png' })).toBeVisible()
    await page.keyboard.press('Escape')

    // Removing a picture frees its URL and keeps the others.
    await chat.getByRole('button', { name: 'Remove beach.png' }).click()
    await expect(waiting.locator('img')).toHaveCount(1)
    await expect(waiting.locator('img[alt="sunset.png"]')).toHaveJSProperty('naturalWidth', 320)

    await chat.getByRole('button', { name: 'Send message' }).click()
    const sent = chat.locator('.pv-content-bubble')
    const picture = sent.locator('img[alt="sunset.png"]')
    await expect(picture).toHaveJSProperty('naturalWidth', 320)
    await expect(picture).toHaveAttribute('src', /^\/api\/v1\/spaces\/.+\/attachments\/sunset\.png$/)
    await expect(sent.getByRole('listitem').filter({ hasText: 'notes.pdf' })).toBeVisible()
    await shots(page, 'pictures-sent')

    await sent.getByRole('button', { name: 'Open sunset.png' }).click()
    const large = page.getByRole('dialog', { name: 'sunset.png' })
    await expect(large.locator('img')).toHaveJSProperty('naturalWidth', 320)
    await shots(page, 'pictures-open')
    await page.keyboard.press('Escape')
    await expect(large).toHaveCount(0)

    // A picture whose file is gone shows by name, in a browser that has not kept it.
    rmSync(join(polvo.dataDir, 'attachments'), { recursive: true })
    const other = await browser.newContext({ storageState: await page.context().storageState() })
    const later = await other.newPage()
    await later.goto(page.url())
    const bubble = later.getByRole('region', { name: 'Chat with Polvo' }).locator('.pv-content-bubble')
    await expect(bubble.getByRole('listitem').filter({ hasText: 'sunset.png' })).toBeVisible()
    await expect(bubble.locator('img')).toHaveCount(0)
    await other.close()
  } finally {
    await polvo.stop()
  }
})
