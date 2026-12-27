import { expect, test } from '@playwright/test'
import { expectNoHiddenLink, expectNoWayOut } from './htmlPage'
import { signIn, startPolvo } from './polvo'

// The engine of the iPhone keeps a frame apart in its own way.
test.use({ browserName: 'webkit', hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } })

test('on an iPhone too, a page cannot read the app or the session, and reaches nobody', async ({ page }) => {
  const polvo = await startPolvo(4332, 20)
  try {
    await signIn(page, polvo)
    await expectNoWayOut(page, polvo)
    const { width } = (await page.locator('iframe').boundingBox())!
    expect(width).toBe(390)
  } finally {
    await polvo.stop()
  }
})

test('on an iPhone too, no text of a page hides a link from Polvo', async ({ page }) => {
  const polvo = await startPolvo(4332, 20)
  try {
    await signIn(page, polvo)
    await expectNoHiddenLink(page, polvo)
  } finally {
    await polvo.stop()
  }
})
