import { expect, test } from '@playwright/test'
import { startPolvo, type Polvo } from './polvo'

test.describe('Polvo as an installed app', () => {
  let polvo: Polvo

  test.beforeEach(async () => {
    polvo = await startPolvo(4214, 20)
  })
  test.afterEach(async () => {
    await polvo?.stop()
  })

  test('the browser can install it', async ({ page }) => {
    await page.goto(polvo.url)
    const cdp = await page.context().newCDPSession(page)
    const manifest = await cdp.send('Page.getAppManifest')
    expect(manifest.url).toBe(`${polvo.url}/manifest.webmanifest`)
    expect(manifest.errors).toEqual([])
    const { installabilityErrors } = await cdp.send('Page.getInstallabilityErrors')
    // A Playwright page is an incognito one, where nothing can be installed.
    expect(installabilityErrors.filter((e) => e.errorId !== 'in-incognito')).toEqual([])
    const icon = await page.request.get(`${polvo.url}/icons/apple-touch-icon.png`)
    expect(icon.headers()['content-type']).toBe('image/png')
  })

  test('a new version shows on the next launch', async ({ page }) => {
    const launch = await page.goto(polvo.url)
    expect(launch!.headers()['cache-control']).toBe('no-cache')
    const script = await page.locator('script[type="module"]').getAttribute('src')
    const built = await page.request.get(polvo.url + script)
    expect(built.headers()['cache-control']).toContain('immutable')
    // A file of a version that is gone must not be cached as the web page.
    expect((await page.request.get(`${polvo.url}/assets/index-gone.js`)).status()).toBe(404)
  })

  test('the title bar follows the theme', async ({ page }) => {
    const barColour = () =>
      page.evaluate(
        () =>
          [...document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')].find(
            (meta) => matchMedia(meta.media).matches,
          )?.content,
      )
    await page.emulateMedia({ colorScheme: 'dark' })
    await page.goto(polvo.url)
    await expect.poll(barColour).toBe('#0f1110')
    await page.evaluate(() => localStorage.setItem('pv2.theme', JSON.stringify('light')))
    await page.reload()
    await expect.poll(barColour).toBe('#f6f7f5')
  })
})
