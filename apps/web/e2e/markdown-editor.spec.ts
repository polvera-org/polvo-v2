import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { shots, signIn, startPolvo, type Polvo } from './polvo'

const NOTE = `---
title:   Fire drill
---

# Fire *drill*

A first paragraph that is hard
wrapped, with [a link](https://example.com).

* one
* two

- [ ] open
- [x] done

| Name | Amount |
|:--|--:|
| Paper | 12 |

<details>Kept as it is</details>

The last words.`

let polvo: Polvo
let project = ''

const onDisk = (name: string) => join(project, name)
const read = (name: string) => readFileSync(onDisk(name), 'utf8')
const pane = (page: Page, name: string) => page.getByRole('region', { name, exact: true })
const editor = (page: Page, name = 'note.md') => page.getByRole('textbox', { name: `Edit ${name}` })
const button = (page: Page, name: string, file = 'note.md') =>
  pane(page, file).getByRole('button', { name, exact: true })
const unsaved = (page: Page) => pane(page, 'note.md').getByTitle('Unsaved changes')
const draft = (page: Page) =>
  page.evaluate(() => Object.keys(localStorage).filter((key) => key.includes('polvo:file-draft:')).length)

async function openFile(page: Page, name: string, text?: string) {
  if (text !== undefined) writeFileSync(onDisk(name), text)
  await page.locator('.explorer').getByRole('button', { name, exact: true }).click()
  await expect(pane(page, name)).toBeVisible()
}

async function openToEdit(page: Page, text: string) {
  await openFile(page, 'note.md', text)
  if (text) await button(page, 'Edit').click()
  await expect(editor(page)).toBeVisible()
}

/** Puts the caret behind some words. */
const caretAfter = (page: Page, words: string) =>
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

test.describe.serial('Markdown is edited as a document', () => {
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4284, 40)
    project = mkdtempSync(join(tmpdir(), 'polvo-e2e-project-'))
    for (const name of ['note.md', 'other.md']) writeFileSync(onDisk(name), 'At first\n')
    page = await (await browser.newContext({ viewport: { width: 1440, height: 900 } })).newPage()
    await signIn(page, polvo)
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
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
    rmSync(project, { recursive: true, force: true })
  })

  test.beforeEach(async () => {
    writeFileSync(onDisk('note.md'), 'At first\n')
    await page.evaluate(() => localStorage.clear())
    await page.reload()
    await page.locator('.explorer').getByRole('button', { name: 'Expand app', exact: true }).click()
  })

  test('a file that is only opened keeps every byte, and has no draft', async () => {
    await openToEdit(page, NOTE)
    await expect(editor(page)).toBeFocused()
    await shots(page, 'markdown-editor')
    await button(page, 'Markdown').click()
    await expect(editor(page)).toHaveValue(NOTE)
    await button(page, 'Visual').click()
    await expect(editor(page).getByRole('heading', { name: 'Fire drill' })).toBeVisible()
    await expect(unsaved(page)).toHaveCount(0)
    expect(await draft(page)).toBe(0)
    await button(page, 'Cancel').click()
    await expect(pane(page, 'note.md').getByRole('article')).toBeVisible()
    expect(read('note.md')).toBe(NOTE)
  })

  test('no word moves when the editor opens, also in the middle of a note', async () => {
    // Without the HTML, which the preview shows as plain text and the editor as a block of its own.
    const long = NOTE.replace(/<details>.*\n\n/, '') + '\n\nMore words to scroll past.'.repeat(60)
    await openFile(page, 'note.md', long)
    await expect(pane(page, 'note.md').getByRole('article')).toContainText('The last words.')
    const words = () =>
      pane(page, 'note.md')
        .locator('.md-doc')
        .evaluate((root) => {
          const found: [string, number, number][] = []
          const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
          for (let node = walker.nextNode(); node; node = walker.nextNode()) {
            // The name of a checkbox, which nobody sees, and the bar of a table.
            if (node.parentElement!.closest('label, .md-bar')) continue
            for (const match of node.textContent!.matchAll(/\w+/g)) {
              const range = document.createRange()
              range.setStart(node, match.index)
              range.setEnd(node, match.index + match[0].length)
              const { x, y } = range.getBoundingClientRect()
              found.push([match[0], x, y])
            }
          }
          return found
        })
    for (const top of [0, 300]) {
      await pane(page, 'note.md')
        .locator('.pv-content-scroll')
        .evaluate((el, top) => (el.scrollTop = top), top)
      const before = await words()
      await button(page, 'Edit').click()
      await expect(editor(page)).toBeFocused()
      const after = await words()
      expect(after.map(([word]) => word)).toEqual(before.map(([word]) => word))
      after.forEach(([word, x, y], i) => {
        expect(Math.abs(x - before[i][1]), word).toBeLessThanOrEqual(1)
        expect(Math.abs(y - before[i][2]), word).toBeLessThanOrEqual(1)
      })
      await button(page, 'Cancel').click()
    }
  })

  test('a window of another height keeps the reading place, and a caret that it covers comes back', async () => {
    const { width, height } = page.viewportSize()!
    await openToEdit(page, 'Some words.\n\n'.repeat(120))
    const scroll = pane(page, 'note.md').locator('.pv-content-scroll')
    await scroll.evaluate((el) => (el.scrollTop = 1500))
    await page.setViewportSize({ width, height: height - 300 })
    await page.setViewportSize({ width, height })
    await page.waitForTimeout(200)
    expect(await scroll.evaluate((el) => el.scrollTop)).toBe(1500)

    await page.mouse.click(width / 2, height - 80)
    await page.setViewportSize({ width, height: height - 300 })
    const caret = () => page.evaluate(() => getSelection()!.getRangeAt(0).getBoundingClientRect().bottom)
    await expect.poll(caret).toBeLessThan(height - 300)
    expect(await scroll.evaluate((el) => el.scrollTop)).toBeGreaterThan(1500)
    await page.setViewportSize({ width, height })
    await button(page, 'Cancel').click()
  })

  test('a save changes only the block that was edited, and both ways of editing share one draft', async () => {
    await openToEdit(page, NOTE)
    await caretAfter(page, 'The last')
    await page.keyboard.type(' few')
    await expect(unsaved(page)).toBeVisible()
    const edited = NOTE.replace('The last', 'The last few')
    await button(page, 'Markdown').click()
    await expect(editor(page)).toHaveValue(edited)
    await editor(page).fill(edited.replace('| 12 |', '| 13 |'))
    await button(page, 'Visual').click()
    await expect(editor(page).getByRole('cell', { name: '13' })).toBeVisible()

    await page.reload()
    await expect(editor(page)).toContainText('The last few words.')
    // Text that comes back to what is on disk is no draft.
    await button(page, 'Markdown').click()
    await editor(page).fill(NOTE)
    await expect(unsaved(page)).toHaveCount(0)
    await editor(page).fill(edited)
    await button(page, 'Visual').click()

    await editor(page).getByRole('checkbox').first().click()
    await editor(page).press('ControlOrMeta+s')
    await expect(editor(page)).toHaveCount(0)
    expect(read('note.md')).toBe(edited.replace('- [ ] open', '- [x] open'))
  })

  test('the properties are edited without the lines around them', async () => {
    await openToEdit(page, NOTE)
    // The caret starts in the text, not in the properties.
    await page.keyboard.type('Our ')
    await expect(editor(page).getByRole('heading', { name: 'Our Fire drill' })).toBeVisible()
    await caretAfter(page, 'drill')
    await page.keyboard.type(' plan')
    await button(page, 'Save').click()
    await expect(editor(page)).toHaveCount(0)
    expect(read('note.md')).toBe(NOTE.replace('title:   Fire drill', 'title:   Fire drill plan').replace('# Fire', '# Our Fire'))
  })

  test('two tabs show one draft, and the caret stays where someone types', async () => {
    await openToEdit(page, 'One two.\n')
    const other = await page.context().newPage()
    await other.goto(polvo.url)
    await other.getByRole('tab', { name: 'note.md' }).click()
    await button(other, 'Edit').click()
    await expect(editor(other)).toBeFocused()

    await caretAfter(page, 'One')
    await page.keyboard.type(' and')
    await expect(editor(other)).toHaveText('One and two.')
    await page.keyboard.type(' a half')
    await expect(editor(page)).toHaveText('One and a half two.')
    await expect(editor(other)).toHaveText('One and a half two.')
    await other.close()
  })

  test('a file that changes on disk shows by itself, and with a draft the user chooses', async () => {
    await openToEdit(page, 'Mine.\n')
    writeFileSync(onDisk('note.md'), 'From an agent.\n')
    await expect(editor(page)).toHaveText('From an agent.')
    await expect(editor(page)).toBeFocused()

    await caretAfter(page, 'From an')
    await page.keyboard.type(' old')
    writeFileSync(onDisk('note.md'), 'Theirs.\n')
    const alert = pane(page, 'note.md').getByRole('alert')
    await expect(alert).toContainText('This file changed on disk.')
    await expect(editor(page)).toHaveText('From an old agent.')
    await button(page, 'Save mine').click()
    await expect(editor(page)).toHaveCount(0)
    expect(read('note.md')).toBe('From an old agent.\n')

    await button(page, 'Edit').click()
    await page.keyboard.type('New ')
    writeFileSync(onDisk('note.md'), 'Theirs again.\n')
    await button(page, 'Use version on disk').click()
    await expect(pane(page, 'note.md').getByRole('article')).toHaveText('Theirs again.')
    expect(await draft(page)).toBe(0)
  })

  test('Markdown that is typed becomes what it means, and one undo takes that back', async () => {
    const typed: [string, string, string][] = [
      ['# ', 'h1', '# '],
      ['### ', 'h3', '### '],
      ['- ', 'ul', '- '],
      ['1. ', 'ol', '1. '],
      ['> ', 'blockquote', '> '],
      ['[ ] ', 'ul[data-type=taskList]', '[ ] '],
      ['- [ ] ', 'ul[data-type=taskList]', '[ ] '],
      ['``` ', 'pre', '``` '],
      ['---', 'hr', '---'],
      ['**bold**', 'strong', '**bold**'],
      ['*soft*', 'em', '*soft*'],
      ['`code`', 'code', '`code`'],
      ['~~gone~~', 's', '~~gone~~'],
    ]
    await openToEdit(page, '')
    await expect(editor(page)).not.toBeFocused()
    await editor(page).click()
    for (const [text, element, back] of typed) {
      await page.keyboard.type(text)
      await expect(editor(page).locator(element), text).toHaveCount(1)
      await page.keyboard.press('ControlOrMeta+z')
      await expect(editor(page).locator(element), text).toHaveCount(0)
      expect((await editor(page).textContent())!.replace(/\u00a0/g, ' ')).toBe(back)
      await page.keyboard.press('ControlOrMeta+a')
      await page.keyboard.press('Backspace')
      // A list stays when its text goes.
      while (await editor(page).locator('li').count()) await page.keyboard.press('Backspace')
    }
    await expect(unsaved(page)).toHaveCount(0)
  })

  test('lists, headings and the end of the page follow the keys', async () => {
    await openToEdit(page, 'Text\n\n## Head\n')
    await caretAfter(page, 'Text')
    await page.keyboard.press('ArrowRight')
    await page.keyboard.press('Backspace')
    await expect(editor(page).getByRole('heading')).toHaveCount(0)
    await expect(editor(page).locator('p')).toHaveText(['Text', 'Head', ''])

    // The empty space under the text belongs to the editor.
    const box = (await editor(page).boundingBox())!
    await page.mouse.click(box.x + box.width / 2, box.y + box.height - 20)
    await page.keyboard.type('- one')
    await page.keyboard.press('Enter')
    await page.keyboard.press('Tab')
    await page.keyboard.type('in')
    await page.keyboard.press('Enter')
    await page.keyboard.press('Shift+Tab')
    await page.keyboard.type('two')
    await page.keyboard.press('Enter')
    await page.keyboard.press('Enter')
    await page.keyboard.type('After')
    await page.keyboard.press('Tab')
    await expect(editor(page)).not.toBeFocused()
    await button(page, 'Save').click()
    await expect(editor(page)).toHaveCount(0)
    expect(read('note.md')).toBe('Text\n\nHead\n\n- one\n  - in\n- two\n\nAfter\n')
  })

  test('a table is filled with Tab, and Enter goes on below it', async () => {
    await openToEdit(page, 'Top.\n\n| a | b |\n| --- | --: |\n|  |  |\n\nBelow.\n')
    await caretAfter(page, 'b')
    for (const word of ['one', '1|2', 'three']) {
      await page.keyboard.press('Tab')
      await page.keyboard.type(word)
    }
    await expect(editor(page).getByRole('row')).toHaveCount(3)
    await page.keyboard.press('Shift+Tab')
    await page.keyboard.press('Enter')
    await page.keyboard.press('Enter')
    await page.keyboard.type('Between.')
    await button(page, 'Save').click()
    await expect(editor(page)).toHaveCount(0)
    expect(read('note.md')).toBe(
      'Top.\n\n| a | b |\n| --- | --: |\n| one | 1\\|2 |\n| three |  |\n\nBetween.\n\nBelow.\n',
    )
  })

  test('the bar of a table changes its rows and columns, and never its header', async () => {
    await openToEdit(page, 'Above.\n\n| a | b |\n| --- | --- |\n| c | d |\n')
    const bar = editor(page).locator('.md-table .md-bar')
    await caretAfter(page, 'Above')
    await expect(bar).toBeHidden()
    await caretAfter(page, 'c')
    await expect(bar).toBeVisible()
    await button(page, 'Add row').click()
    await page.keyboard.type('e')
    await button(page, 'Add column').click()
    await page.keyboard.type('f')
    const menu = (name: string) => page.getByRole('button', { name, exact: true })
    await button(page, 'Table actions').click()
    await menu('Align centre').click()
    await caretAfter(page, 'd')
    await button(page, 'Table actions').click()
    await menu('Delete column').click()
    await caretAfter(page, 'a')
    await button(page, 'Table actions').click()
    await expect(menu('Delete row')).toBeDisabled()
    await page.keyboard.press('Escape')
    await expect(menu('Delete row')).toBeHidden()
    await editor(page).press('ControlOrMeta+s')
    await expect(editor(page)).toHaveCount(0)
    expect(read('note.md')).toBe('Above.\n\n| a |  |\n| --- | :-: |\n| c |  |\n| e | f |\n')
  })

  test('text of more lines becomes one line in a cell, and leaves the cells beside it', async () => {
    await openToEdit(page, 'One\n\n- two\n- three\n\n| a | x |\n| --- | --- |\n| b | y |\n')
    await editor(page).evaluate((el) => {
      const three = el.querySelector('li:last-child p')!.firstChild!
      getSelection()!.setBaseAndExtent(el.querySelector('p')!.firstChild!, 0, three, 5)
    })
    await page.keyboard.press('ControlOrMeta+c')
    await caretAfter(page, 'b')
    await page.keyboard.press('ControlOrMeta+v')
    await expect(editor(page).getByRole('cell')).toHaveText(['bOne two three', 'y'])
    await editor(page).evaluate((el) => {
      const clipboardData = new DataTransfer()
      clipboardData.setData('text/plain', ' 4\n\n5\n6')
      el.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }))
    })
    await expect(editor(page).getByRole('cell')).toHaveText(['bOne two three 4 5 6', 'y'])
    await expect(editor(page).getByRole('row')).toHaveCount(2)
  })

  test('an item is checked by a click, by its name, and with the keyboard', async () => {
    const list = '* [ ] Call *Ana*\n* [X] Write\n    - [ ] in\n'
    await openToEdit(page, list)
    const box = (name: string) => editor(page).getByRole('checkbox', { name, exact: true })
    await box('Call Ana').click()
    await expect(box('Call Ana')).toBeChecked()
    await expect(editor(page)).toBeFocused()
    await caretAfter(page, 'in')
    await page.keyboard.press('ControlOrMeta+Enter')
    await expect(box('in')).toBeChecked()
    await expect(box('Write')).toBeChecked()
    await button(page, 'Save').click()
    await expect(editor(page)).toHaveCount(0)
    expect(read('note.md')).toBe(list.replaceAll('[ ]', '[x]'))
  })

  test('a language is chosen for code, and the other words of its fence stay', async () => {
    const code = '~~~js title="a.js"\nlet a = 1\n~~~\n'
    await openToEdit(page, `Text.\n\n${code}`)
    await expect(editor(page).locator('.hljs-keyword')).toHaveText('let')
    await caretAfter(page, 'let')
    await button(page, 'Language').click()
    await page.keyboard.type('python')
    await page.keyboard.press('Enter')
    await expect(editor(page)).toBeFocused()
    await expect(editor(page).locator('.hljs-keyword')).toHaveCount(0)
    // Also when the block is moved.
    await page.keyboard.press('ControlOrMeta+a')
    await page.keyboard.press('ControlOrMeta+x')
    await expect(editor(page)).toHaveText('')
    await page.keyboard.press('ControlOrMeta+v')
    await button(page, 'Save').click()
    await expect(editor(page)).toHaveCount(0)
    expect(read('note.md').replaceAll('```', '~~~').trimEnd()).toBe(`Text.\n\n${code}`.replace('js', 'python').trimEnd())
  })

  test('the keyboard goes into a block of code and out of it', async () => {
    await openToEdit(page, '```\none\ntwo\n```\n')
    await caretAfter(page, 'one')
    await page.keyboard.press('Tab')
    await page.keyboard.type('x')
    await caretAfter(page, 'two')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.type('Below.')
    await caretAfter(page, 'two')
    await page.keyboard.press('Escape')
    await page.keyboard.press('Tab')
    await expect(button(page, 'Language')).toBeFocused()
    await page.keyboard.press('Shift+Tab')
    await expect(editor(page)).toBeFocused()
    await button(page, 'Save').click()
    await expect(editor(page)).toHaveCount(0)
    expect(read('note.md')).toBe('```\none  x\ntwo\n```\n\nBelow.\n')
  })

  test('a tap on a box does not open the keyboard of a phone', async ({ browser }) => {
    const phone = await browser.newContext({
      storageState: await page.context().storageState(),
      hasTouch: true,
      isMobile: true,
      viewport: { width: 390, height: 844 },
    })
    const small = await phone.newPage()
    writeFileSync(onDisk('note.md'), '- [ ] one\n- [ ] two\n')
    await small.goto(polvo.url)
    await small.getByRole('button', { name: 'Show files' }).tap()
    await small.locator('.explorer').getByRole('button', { name: 'note.md', exact: true }).tap()
    await button(small, 'Edit').tap()
    await editor(small).evaluate((el) => (el as HTMLElement).blur())
    const boxes = editor(small).getByRole('checkbox')
    await boxes.nth(1).tap()
    await expect(boxes.nth(1)).toBeChecked()
    await expect(editor(small)).not.toBeFocused()
    const [one, two] = [(await boxes.nth(0).boundingBox())!, (await boxes.nth(1).boundingBox())!]
    expect(two.y - one.y).toBeGreaterThanOrEqual(40)
    await phone.close()
  })

  test('a link opens with Cmd or Ctrl, and a click only puts the caret in it', async () => {
    await page.context().route('https://example.com/**', (route) => route.fulfill({ body: 'A page' }))
    await openToEdit(page, 'See [the other](other.md) and [the web](https://example.com/).\n')
    const link = (name: string) => editor(page).locator('a', { hasText: name })
    await link('the web').click()
    expect(await page.evaluate(() => getSelection()!.anchorNode!.textContent)).toBe('the web')
    expect(page.context().pages()).toHaveLength(1)
    const [web] = await Promise.all([
      page.context().waitForEvent('page'),
      link('the web').click({ modifiers: ['ControlOrMeta'] }),
    ])
    expect(web.url()).toBe('https://example.com/')
    await web.close()
    await link('the other').click({ modifiers: ['ControlOrMeta'] })
    await expect(pane(page, 'other.md')).toBeVisible()
  })

  test('a plan and a very large file are edited as text', async () => {
    await openFile(page, 'work.plan', '# A plan\n')
    await button(page, 'Edit', 'work.plan').click()
    await expect(editor(page, 'work.plan')).toHaveValue('# A plan\n')
    await expect(pane(page, 'work.plan').getByRole('group', { name: 'Editor' })).toHaveCount(0)

    const large = 'word '.repeat(40_001)
    await openFile(page, 'large.md', large)
    await button(page, 'Edit', 'large.md').click()
    await expect(editor(page, 'large.md')).toHaveValue(large)
  })
})
