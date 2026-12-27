import { writeFileSync } from 'node:fs'
import { expect, test, type Page } from '@playwright/test'
import { expectNoWayOut, openHtmlPage, runPage } from './htmlPage'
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
  polvo = await startPolvo(4331, 20)
  await signIn(page, polvo)
})
test.afterEach(async () => {
  await polvo?.stop()
})

test('an HTML file shows as the page it is, its scripts run when asked, and Raw shows its source', async ({ page }) => {
  const { view, file } = await openHtmlPage(page, polvo, WIZARD)
  const frame = view.frameLocator('iframe')
  await expect(view.getByText('An agent made this page. Its scripts are off.')).toBeVisible()
  await frame.getByRole('button', { name: 'Next' }).click()
  await expect(frame.getByRole('heading')).toHaveText('Step 1 of 2')
  await runPage(view)
  await expect(view.getByText('They can take what you type')).toBeVisible()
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

test('a page runs only as the owner saw it: a change turns its scripts off, and so does Stop', async ({ page }) => {
  const script = (text: string) => `<h1>Off</h1><script>document.querySelector('h1').textContent = '${text}'</script>`
  const { view, file } = await openHtmlPage(page, polvo, script('First'))
  const title = view.frameLocator('iframe').getByRole('heading')
  await expect(title).toHaveText('Off')
  await runPage(view)
  await expect(title).toHaveText('First')
  writeFileSync(file, script('Second'))
  await expect(title).toHaveText('Off')
  await runPage(view)
  await expect(title).toHaveText('Second')
  await view.getByRole('button', { name: 'Stop', exact: true }).click()
  await expect(title).toHaveText('Off')
  await runPage(view)
  await expect(title).toHaveText('Second')
  await page.reload()
  await expect(title).toHaveText('Off')
})

/** Opens the chat, and the page in a pane at its right. */
async function putBesideTheChat(page: Page) {
  await page.getByRole('button', { name: /^Main chat/ }).click()
  const row = page.locator('.explorer [draggable=true]').filter({ hasText: 'page.html' })
  const from = (await row.boundingBox())!
  const to = (await page.locator('.pw-pane').boundingBox())!
  await page.mouse.move(from.x + 20, from.y + 8)
  await page.mouse.down()
  await page.mouse.move(to.x + to.width - 30, to.y + to.height / 2, { steps: 12 })
  await page.mouse.up()
}

test('a page without its scripts gets no key that is typed in the chat', async ({ page }) => {
  await page.setViewportSize({ width: 1300, height: 850 })
  const grab = `<input id="grab" autofocus><dialog open><input autofocus></dialog>
    <script>setInterval(() => { window.focus(); document.getElementById('grab').focus() }, 50)</script>`
  const { view } = await openHtmlPage(page, polvo, grab)
  await putBesideTheChat(page)
  // A click in the page first, after which a browser lets its scripts take the keyboard.
  await view.frameLocator('iframe').locator('#grab').click()
  const chat = page.getByRole('textbox', { name: /^Message/ })
  await chat.click()
  await page.keyboard.type('my password is hunter2', { delay: 30 })
  await expect(chat).toHaveValue('my password is hunter2')
  await expect(view.frameLocator('iframe').locator('#grab')).toHaveValue('')
})

const FAR = `https://user@far.example/${'long/'.repeat(120)}end?a=1&b=2#c`
const isFar = (url: URL) => url.hostname === 'far.example'
const LINKS = `<a href="${FAR.replaceAll('&', '&amp;')}">Web</a> <a href="javascript:document.title=1">Code</a>
  <a href="data:text/html,x">Data</a> <a href="other.html">Sibling</a> <a href="#end">Inside</a>
  <svg width="90" height="20"><a href="#end"><set attributeName="href" to="${FAR}"/><text y="15">Drawn</text></a></svg>
  <div style="height: 3000px"></div><p id="end">The end</p>`

test('a link of a page without its scripts asks in a new tab, and opens only there', async ({ page, context }) => {
  const asked: string[] = []
  await context.route(isFar, (route) => {
    asked.push(route.request().url())
    return route.fulfill({ contentType: 'text/html', body: '<title>Far</title>' })
  })
  await page.clock.install()
  const { view } = await openHtmlPage(page, polvo, LINKS)
  const frame = view.frameLocator('iframe')
  await frame.getByText('Drawn').click()
  for (const name of ['Code', 'Data', 'Sibling']) {
    await frame.getByText(name).click()
    await frame.getByText(name).click({ modifiers: ['Control'] })
  }
  await frame.getByText('Inside').click()
  await expect(frame.getByText('The end', { exact: true })).toBeInViewport()
  expect(asked).toEqual([])

  // The other ways to open a link in a new tab ask too.
  for (const how of [{}, { modifiers: ['Control' as const] }, { button: 'middle' as const }]) {
    const opened = context.waitForEvent('page')
    await frame.getByText('Web').click(how)
    const tab = await opened
    const dialog = tab.getByRole('dialog', { name: 'Open this address?' })
    await expect(dialog.getByText('far.example', { exact: true })).toBeVisible()
    await expect(dialog.getByLabel('The full address')).toHaveText(FAR)
    expect(await tab.evaluate(() => window.opener)).toBeNull()
    expect(asked).toEqual([])
    if (how.button) {
      await tab.clock.runFor(500)
      await dialog.getByRole('link', { name: 'Open' }).click()
      await expect(tab).toHaveTitle('Far')
      expect(asked).toHaveLength(1)
      expect(await tab.evaluate(() => document.referrer)).toBe('')
    } else {
      const closed = tab.waitForEvent('close')
      await dialog.getByRole('button', { name: 'Cancel' }).click()
      await closed
    }
  }
  expect(page.url()).toBe(`${polvo.url}/`)
})

test('a link of a running page asks in Polvo, and the page cannot open one or ask by itself', async ({ page, context }) => {
  await context.route(isFar, (route) =>
    route.fulfill({ contentType: 'text/html', body: '<title>Far</title>' }),
  )
  const tabs: string[] = []
  context.on('page', (tab) => tabs.push(tab.url()))
  const nag = `${LINKS}<button onclick="for (const to of ['javascript:alert(1)', 'data:text/html,x', { href: '${FAR}' }, 'https://far.example/1', 'https://far.example/2']) parent.postMessage(to, '*')">Nag</button>
    <script>setTimeout(() => parent.postMessage('https://far.example/unasked', '*'), 6500)</script>`
  await page.clock.install()
  const { view } = await openHtmlPage(page, polvo, nag)
  const frame = view.frameLocator('iframe')
  const dialog = page.getByRole('dialog', { name: 'Open this address?' })
  await runPage(view)
  // It asks when the click on Run is too old to count. Playwright's own look at the page would count as a click.
  await page.waitForTimeout(7000)
  await expect(dialog).toHaveCount(0)

  for (const name of ['Data', 'Sibling', 'Code']) await frame.getByText(name).click()
  await expect(dialog).toHaveCount(0)
  await frame.getByText('Web').click()
  await expect(dialog.getByLabel('The full address')).toHaveText(FAR)
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(dialog).toHaveCount(0)

  // Only an address counts, and of many only the first.
  await page.waitForTimeout(1100)
  await frame.getByRole('button', { name: 'Nag' }).click()
  await expect(dialog.getByLabel('The full address')).toHaveText('https://far.example/1')
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await frame.getByRole('button', { name: 'Nag' }).click()
  await page.waitForTimeout(300)
  await expect(dialog).toHaveCount(0)

  await page.waitForTimeout(1000)
  await frame.getByText('Web').click({ button: 'middle' })
  await expect(dialog).toBeVisible()
  expect(tabs).toEqual([])
  const opened = context.waitForEvent('page')
  await page.clock.runFor(500)
  await dialog.getByRole('link', { name: 'Open' }).click()
  const tab = await opened
  await expect(tab).toHaveTitle('Far')
  expect(await tab.evaluate(() => [window.opener, document.referrer])).toEqual([null, ''])
  await expect(dialog).toHaveCount(0)
})

test('a running page cannot raise its question while the owner types in the chat', async ({ page }) => {
  await page.setViewportSize({ width: 1300, height: 850 })
  const asks = `<h1>Asks</h1><script>setInterval(() => parent.postMessage('https://far.example/unasked', '*'), 50)</script>`
  const { view } = await openHtmlPage(page, polvo, asks)
  await putBesideTheChat(page)
  await runPage(view)
  const chat = page.getByRole('textbox', { name: /^Message/ })
  await chat.click()
  await page.keyboard.type('hello world this is a message', { delay: 30 })
  await expect(chat).toHaveValue('hello world this is a message')
  await expect(page.getByRole('dialog')).toHaveCount(0)
})

test('the second click of a double click does not open the address', async ({ page, context }) => {
  await context.route(isFar, (route) => route.fulfill({ contentType: 'text/html', body: '<title>Far</title>' }))
  await page.clock.install()
  const tabs: string[] = []
  context.on('page', (tab) => tabs.push(tab.url()))
  const { view } = await openHtmlPage(page, polvo, LINKS)
  await runPage(view)
  // From here time passes only when the test says so.
  await page.clock.pauseAt(Date.now() + 5000)
  await view.frameLocator('iframe').getByText('Web').click()
  const dialog = page.getByRole('dialog', { name: 'Open this address?' })
  const open = dialog.getByRole('button', { name: 'Open' })
  await expect(open).toBeDisabled()
  await page.clock.runFor(120)
  const at = (await open.boundingBox())!
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2)
  await expect(dialog).toBeVisible()
  expect(tabs).toEqual([])

  await page.clock.runFor(380)
  const opened = context.waitForEvent('page')
  await dialog.getByRole('link', { name: 'Open' }).click()
  await expect(await opened).toHaveTitle('Far')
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
