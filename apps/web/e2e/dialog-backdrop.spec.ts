import { expect, test } from '@playwright/test'
import { signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

test.describe('a dialog', () => {
  let polvo: Polvo

  test.afterEach(async () => {
    await polvo?.stop()
  })

  test('stays open after a drag out of it, and closes on a click on the backdrop', async ({ page }) => {
    polvo = await startPolvo(4210, 20)
    await signIn(page, polvo)
    await skipOnboarding(page)

    await page.getByRole('button', { name: 'Search', exact: true }).click()
    const dialog = page.locator('dialog[open]')
    const field = dialog.getByRole('combobox', { name: 'Find anything' })
    await field.fill('a few words to select')
    const box = (await field.boundingBox())!
    const outside = { x: 10, y: 10 }

    // Selecting text past the edge of the dialog ends outside it.
    await page.mouse.move(box.x + box.width - 4, box.y + box.height / 2)
    await page.mouse.down()
    await page.mouse.move(outside.x, outside.y, { steps: 5 })
    await page.mouse.up()
    await expect(dialog).toBeVisible()

    // A press that starts outside and ends inside keeps it open too.
    await page.mouse.move(outside.x, outside.y)
    await page.mouse.down()
    await page.mouse.move(box.x + 4, box.y + box.height / 2, { steps: 5 })
    await page.mouse.up()
    await expect(dialog).toBeVisible()

    await page.mouse.click(outside.x, outside.y)
    await expect(dialog).toHaveCount(0)
  })
})
