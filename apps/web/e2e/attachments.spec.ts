import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { shots, signIn, startPolvo } from './polvo'

test('files reach the chat by paperclip, drop and paste', async ({ page }) => {
  const polvo = await startPolvo(4236, 40, '--dev-space', 's1')
  try {
    await page.setViewportSize({ width: 1440, height: 900 })
    await signIn(page, polvo)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const send = chat.getByRole('button', { name: 'Send message' })
    const waiting = chat.locator('form').getByRole('listitem')
    await expect(send).toBeDisabled()

    const chooser = page.waitForEvent('filechooser')
    await chat.getByRole('button', { name: 'Attach files' }).click()
    await (
      await chooser
    ).setFiles([
      { name: 'Quarterly report.pdf', mimeType: 'application/pdf', buffer: Buffer.from('pdf') },
      { name: 'wrong.txt', mimeType: 'text/plain', buffer: Buffer.from('wrong') },
    ])
    await expect(waiting).toHaveText(['Quarterly report.pdf', 'wrong.txt'])
    await chat.getByRole('button', { name: 'Remove wrong.txt' }).click()

    const files = await page.evaluateHandle(() => {
      const data = new DataTransfer()
      data.items.add(
        new File(['png'], 'a-long-name-of-a-screenshot-from-the-phone.png', { type: 'image/png' }),
      )
      return data
    })
    await chat.dispatchEvent('dragenter', { dataTransfer: files })
    await expect(chat.getByText('Drop files for Polvo')).toBeVisible()
    await shots(page, 'drop')
    await chat.dispatchEvent('drop', { dataTransfer: files })
    await expect(chat.getByText('Drop files for Polvo')).toHaveCount(0)
    await expect(waiting).toHaveCount(2)
    await composer.evaluate((box) => {
      const clipboardData = new DataTransfer()
      clipboardData.items.add(new File(['pasted'], 'image.png', { type: 'image/png' }))
      box.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }))
    })
    await expect(waiting).toHaveCount(3)

    await composer.fill('Look at these')
    await shots(page, 'composer')

    // A failed upload loses nothing.
    await page.route('**/attachments?*', (route) => route.abort())
    await send.click()
    await expect(chat.getByRole('alert')).toBeVisible()
    await expect(waiting).toHaveCount(3)
    await expect(composer).toHaveValue('Look at these')
    await page.unroute('**/attachments?*')

    await send.click()
    const sent = chat.locator('.pv-content-bubble')
    const names = ['Quarterly-report.pdf', 'a-long-name-of-a-screenshot-from-the-phone.png', 'image.png']
    await expect(sent.getByRole('listitem')).toHaveText(names)
    await expect(sent.locator('p')).toHaveText('Look at these')
    await expect(waiting).toHaveCount(0)
    await expect(composer).toHaveValue('')
    await expect(chat.getByRole('button', { name: 'Attach files' })).toBeVisible()

    const threads = join(polvo.dataDir, 'attachments')
    const [thread] = readdirSync(threads)
    expect(readdirSync(join(threads, thread)).sort()).toEqual([...names].sort())
    expect(readFileSync(join(threads, thread, names[0]), 'utf8')).toBe('pdf')

    await page.reload()
    await expect(sent.getByRole('listitem')).toHaveText(names)
    await shots(page, 'sent')
  } finally {
    await polvo.stop()
  }
})
