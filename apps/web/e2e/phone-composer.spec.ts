import { expect, test } from '@playwright/test'
import { signIn, startPolvo } from './polvo'

test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } })

test('on a phone Return adds a line, and the send button sends', async ({ page }) => {
  const polvo = await startPolvo(4251, 40, '--dev-space', 's1')
  try {
    await signIn(page, polvo)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const box = chat.getByRole('textbox')
    await box.click()
    await box.pressSequentially('One')
    await box.press('Enter')
    await box.pressSequentially('Two')
    await expect(box).toHaveValue('One\nTwo')

    await chat.getByRole('button', { name: 'Send message' }).click()
    await expect(chat.getByText('Scripted reply complete')).toBeVisible()
    await expect(box).toHaveValue('')
  } finally {
    await polvo.stop()
  }
})
