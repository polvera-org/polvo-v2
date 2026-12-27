import { mkdirSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { join } from 'node:path'
import { expect, type Locator, type Page } from '@playwright/test'
import type { Polvo } from './polvo'

/** Puts a page in the wiki of the open space, and shows it in the file viewer. */
export async function openHtmlPage(page: Page, polvo: Polvo, html: string) {
  const root = join(polvo.dataDir, 'space')
  const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
    headers: { Origin: polvo.url },
    data: { root_path: root, name: 'Pages' },
  })
  expect(created.ok()).toBe(true)
  mkdirSync(join(root, 'wiki'), { recursive: true })
  const file = join(root, 'wiki/page.html')
  writeFileSync(file, html)
  await page.reload()
  // On a phone the files are in a drawer.
  const drawer = page.getByRole('button', { name: 'Show files' })
  const row = page.locator('.explorer').getByRole('button', { name: 'page.html', exact: true })
  await expect(row.or(drawer).first()).toBeVisible()
  if (await drawer.isVisible()) await drawer.click()
  await row.click()
  return { file, view: page.getByRole('region', { name: 'page.html', exact: true }) }
}

export const runPage = (view: Locator) => view.getByRole('button', { name: "Run this page's scripts" }).click()

/** The page tries each way to the app, to the session and out, and says which ones it could read. */
const escape = (app: string, outside: string) => `<!doctype html>
<style>@import '${outside}/import'; @font-face { font-family: far; src: url(${outside}/font) } p { font-family: far; background: url(${outside}/background) }</style>
<p id="done">Trying…</p>
<link rel="preconnect" href="${outside}"><img src="${outside}/picture"><script src="${outside}/script"></script><link rel="stylesheet" href="${outside}/style">
<iframe src="${app}/api/v1/spaces"></iframe><iframe src="${outside}/frame"></iframe>
<form id="form" method="post" action="${app}/api/v1/spaces"><input name="name" value="x"></form>
<a id="away" href="${outside}/link">Away</a> <a id="sibling" href="other.html">Sibling</a>
<script>
const reads = {
  cookie: () => { if (!document.cookie) throw 0 },
  storage: () => localStorage.length,
  parent: () => parent.document.title,
  address: () => parent.location.href,
  frame: () => frameElement.ownerDocument.title,
  top: () => { top.location = '${outside}/top'; throw 0 },
  popup: () => { if (!open('${outside}/popup')) throw 0 },
  form: () => { document.getElementById('form').submit(); throw 0 },
  beacon: () => { navigator.sendBeacon('${outside}/beacon'); throw 0 },
  socket: () => { new WebSocket('${outside.replace('http', 'ws')}/socket'); throw 0 },
}
const got = []
for (const [name, read] of Object.entries(reads)) try { read(); got.push(name) } catch {}
const asks = ['${app}/api/v1/spaces', '${outside}/fetch'].map((url) =>
  fetch(url, { credentials: 'include', mode: 'no-cors' }).then(() => got.push(url), () => {}))
Promise.all(asks).then(() => { document.getElementById('done').textContent = 'Got: ' + (got.join() || 'nothing') })
</script>
<button onclick="location = '${outside}/moved?typed=secret'">Move</button>`

/** Shows a page that tries to get out, and checks that it reads nothing and reaches nobody. */
export async function expectNoWayOut(page: Page, polvo: Polvo) {
  const reached: string[] = []
  const server = createServer((request, response) => {
    reached.push(request.url!)
    response.end()
  }).listen(0, '127.0.0.1')
  await new Promise((done) => server.once('listening', done))
  try {
    const outside = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
    // A request that the policy stops has no response.
    page.on('response', (response) => {
      if (response.frame() !== page.mainFrame()) reached.push(response.url())
    })
    page.context().on('page', (popup) => reached.push(`popup ${popup.url()}`))
    // The session's own cookie is hidden from every script. This one is not.
    await page.evaluate(() => (document.cookie = 'readable=yes'))
    const { view } = await openHtmlPage(page, polvo, escape(polvo.url, outside))
    const frame = view.frameLocator('iframe')
    // Without its scripts it does not even try.
    await page.waitForTimeout(500)
    await expect(frame.locator('#done')).toHaveText('Trying…')
    expect(reached).toEqual([])
    // No request shows that a browser went to a host only to be ready, so look at what the frame was given.
    expect(await view.locator('iframe').getAttribute('srcdoc')).not.toContain('preconnect')
    await runPage(view)
    await expect(frame.locator('#done')).toHaveText('Got: nothing')
    // A link leaves the page where it is. One to the web asks first.
    await frame.getByText('Away').click()
    await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click()
    await frame.getByText('Sibling').click()
    await expect(frame.locator('#done')).toHaveText('Got: nothing')
    // Last, because a browser may show an error in place of the page.
    await frame.getByRole('button', { name: 'Move' }).click()
    await page.waitForTimeout(500)
    expect(reached).toEqual([])
    expect(page.url()).toBe(`${polvo.url}/`)
    await expect(view).toBeVisible()
  } finally {
    server.close()
  }
}
