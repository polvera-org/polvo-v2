import { writeFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { expectNoWayOut, openHtmlPage } from './htmlPage'
import { signIn, startPolvo, type Polvo } from './polvo'

const WIZARD = `<!doctype html>
<html lang="en"><head><title>Setup</title><style>.step { display: none } .step.on { display: block }</style></head>
<body>
<section class="step on"><h1>Step 1 of 2</h1><button onclick="go(1)">Next</button></section>
<section class="step"><h1>Step 2 of 2</h1><a href="#end">To the end</a><div style="height: 3000px"></div><p id="end">The end</p></section>
<script>
function go(to) { document.querySelectorAll('.step').forEach((step, at) => step.classList.toggle('on', at === to)) }
</script></body></html>`

let polvo: Polvo
test.beforeEach(async ({ page }) => {
  polvo = await startPolvo(4315, 20)
  await signIn(page, polvo)
})
test.afterEach(async () => {
  await polvo?.stop()
})

test('an HTML file shows as the page it is, its script runs, and Raw shows its source', async ({ page }) => {
  const { view, file } = await openHtmlPage(page, polvo, WIZARD)
  const frame = view.frameLocator('iframe')
  await frame.getByRole('button', { name: 'Next' }).click()
  await expect(frame.getByRole('heading')).toHaveText('Step 2 of 2')
  await frame.getByRole('link', { name: 'To the end' }).click()
  await expect(frame.getByText('The end', { exact: true })).toBeInViewport()

  await view.getByRole('button', { name: 'Raw', exact: true }).click()
  await expect(view.locator('iframe')).toHaveCount(0)
  await expect(view.locator('pre code')).toHaveText(WIZARD)
  await expect(view.locator('.hljs-name').first()).toHaveText('html')

  await view.getByRole('button', { name: 'Preview', exact: true }).click()
  await expect(frame.getByRole('heading')).toHaveText('Step 1 of 2')
  writeFileSync(file, '<h1>Written again</h1>')
  await expect(frame.getByRole('heading')).toHaveText('Written again')
})

test('a page cannot read the app or the session, and reaches nobody', async ({ page }) => {
  await expectNoWayOut(page, polvo)
})

test('a page that froze the app does not start again by itself', async ({ page, context }) => {
  const { view, file } = await openHtmlPage(page, polvo, '<h1>Fine</h1>')
  await expect(view.frameLocator('iframe').getByRole('heading')).toHaveText('Fine')
  await expect.poll(() => page.evaluate(() => Object.values(localStorage).join())).toContain('page.html')
  writeFileSync(file, '<script>for (;;);</script>')
  await expect
    .poll(() => Promise.race([page.evaluate(() => false), new Promise((frozen) => setTimeout(frozen, 1000, true))]))
    .toBe(true)

  const again = await context.newPage()
  await again.goto(polvo.url)
  const pane = again.getByRole('region', { name: 'page.html', exact: true })
  await expect(pane.getByText('This page did not finish loading last time')).toBeVisible()
  await expect(pane.locator('iframe')).toHaveCount(0)
  writeFileSync(file, '<h1>Repaired</h1>')
  await pane.getByRole('button', { name: 'Show the page anyway' }).click()
  await expect(pane.frameLocator('iframe').getByRole('heading')).toHaveText('Repaired')
})

test('the pane of a page takes a drop, and a click in the page picks it', async ({ page }) => {
  await page.setViewportSize({ width: 1300, height: 850 })
  const { view } = await openHtmlPage(page, polvo, '<h1>Fine</h1>')
  const other = page.locator('.explorer [draggable=true]').filter({ hasText: 'index.md' })
  const from = (await other.boundingBox())!
  const to = (await view.locator('iframe').boundingBox())!
  await page.mouse.move(from.x + 20, from.y + 8)
  await page.mouse.down()
  await page.mouse.move(to.x + to.width - 30, to.y + to.height / 2, { steps: 12 })
  await page.mouse.up()
  const panes = page.locator('.pw-pane')
  await expect(panes).toHaveCount(2)
  const paneOfPage = panes.filter({ has: page.locator('iframe') })
  await expect(paneOfPage).toHaveAttribute('data-active', 'false')
  await view.frameLocator('iframe').getByRole('heading').click()
  await expect(paneOfPage).toHaveAttribute('data-active', 'true')
})
