import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, type Browser, type Page } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

let project = ''

export const onDisk = (name: string) => join(project, name)
export const read = (name: string) => readFileSync(onDisk(name), 'utf8')
export const pane = (page: Page, name: string) => page.getByRole('region', { name, exact: true })
export const editor = (page: Page, name = 'note.md') => page.getByRole('textbox', { name: `Edit ${name}` })
export const button = (page: Page, name: string, file = 'note.md') =>
  pane(page, file).getByRole('button', { name, exact: true })

export const toolbar = (page: Page) => page.getByRole('toolbar', { name: 'Formatting' })
export const tool = (page: Page, name: string) => toolbar(page).getByRole('button', { name, exact: true })

/** A server with one space, which has the project `app` with `note.md` and `other.md`. */
export async function startProject(browser: Browser, port: number): Promise<{ polvo: Polvo; page: Page; stop: () => Promise<void> }> {
  const polvo = await startPolvo(port, 40)
  project = mkdtempSync(join(tmpdir(), 'polvo-e2e-project-'))
  for (const name of ['note.md', 'other.md']) writeFileSync(onDisk(name), 'At first\n')
  const page = await (await browser.newContext({ viewport: { width: 1440, height: 900 } })).newPage()
  const stop = async () => {
    await page.context().close()
    await polvo.stop()
    rmSync(project, { recursive: true, force: true })
  }
  await signIn(page, polvo).catch(async (err) => {
    await stop()
    throw err
  })
  const headers = { Origin: polvo.url }
  const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
    headers,
    data: { root_path: join(polvo.dataDir, 'space'), name: 'Writing' },
  })
  const attached = await page.request.post(
    `${polvo.url}/api/v1/spaces/${(await created.json()).id}/projects`,
    { headers, data: { local_path: project, alias: 'app' } },
  )
  expect(attached.ok()).toBe(true)
  return { polvo, page, stop }
}

/** The page as after a visit, without drafts, and with the files of the project in sight. */
export async function startAgain(page: Page) {
  writeFileSync(onDisk('note.md'), 'At first\n')
  await page.evaluate(() => localStorage.clear())
  await page.reload()
  await page.locator('.explorer').getByRole('button', { name: 'Expand app', exact: true }).click()
}

export async function openFile(page: Page, name: string, text?: string) {
  if (text !== undefined) writeFileSync(onDisk(name), text)
  await page.locator('.explorer').getByRole('button', { name, exact: true }).click()
  await expect(pane(page, name)).toBeVisible()
}

export async function openToEdit(page: Page, text: string) {
  await openFile(page, 'note.md', text)
  if (text) await button(page, 'Edit').click()
  await expect(editor(page)).toBeVisible()
}

/** Puts the caret behind some words. */
export const caretAfter = (page: Page, words: string) =>
  editor(page).evaluate((root, words) => {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const at = node.textContent!.indexOf(words)
      if (at < 0) continue
      ;(root as HTMLElement).focus()
      return getSelection()!.collapse(node, at + words.length)
    }
    throw new Error(`No "${words}" in the editor`)
  }, words)

/** Selects from the start of some words to the end of others, which can be the same. */
export const select = (page: Page, from: string, to = from) =>
  editor(page).evaluate(
    (root, [from, to]) => {
      const find = (words: string) => {
        const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
        for (let node = walker.nextNode(); node; node = walker.nextNode()) {
          const at = node.textContent!.indexOf(words)
          if (at >= 0) return [node, at] as const
        }
        throw new Error(`No "${words}" in the editor`)
      }
      const [[start, at], [end, before]] = [find(from), find(to)]
      ;(root as HTMLElement).focus()
      getSelection()!.setBaseAndExtent(start, at, end, before + to.length)
    },
    [from, to],
  )

/** Pastes what another app put on the clipboard, by its types. */
export const paste = (page: Page, data: Record<string, string>, file?: string) =>
  page.evaluate(
    ([data, file]) => {
      const clipboardData = new DataTransfer()
      for (const [type, text] of Object.entries(data)) clipboardData.setData(type, text)
      if (file) clipboardData.items.add(new File(['data'], file, { type: 'image/png' }))
      document.activeElement!.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }))
    },
    [data, file] as const,
  )

export async function save(page: Page) {
  await button(page, 'Save').click()
  await expect(editor(page)).toHaveCount(0)
  return read('note.md')
}

/** `note.md` in the editor of a phone, signed in as in `page`. */
export async function onPhone(browser: Browser, page: Page, text: string, width = 390) {
  const context = await browser.newContext({
    storageState: await page.context().storageState(),
    hasTouch: true,
    isMobile: true,
    viewport: { width, height: 844 },
  })
  const phone = await context.newPage()
  writeFileSync(onDisk('note.md'), text)
  await phone.goto(new URL(page.url()).origin)
  await phone.getByRole('button', { name: 'Show files' }).tap()
  await phone.locator('.explorer').getByRole('button', { name: 'note.md', exact: true }).tap()
  await button(phone, 'Edit').tap()
  await expect(editor(phone)).toBeFocused()
  return phone
}
