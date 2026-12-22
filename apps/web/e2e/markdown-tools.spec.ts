import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Browser, type Page } from '@playwright/test'
import { button, caretAfter, editor, onDisk, openToEdit, paste, read, save, select, startAgain, startProject } from './markdownEditor'
import { shots, type Polvo } from './polvo'

let polvo: Polvo
let page: Page
let stop: (() => Promise<void>) | undefined

test.beforeAll(async ({ browser }) => {
  ;({ polvo, page, stop } = await startProject(browser, 4290))
})
test.afterAll(() => stop?.())
test.beforeEach(() => startAgain(page))

const code = (mode: string, text: string) => ({
  'text/plain': text,
  'text/html': `<div style="color: #d4d4d4;font-family: Menlo;white-space: pre;"><div><span style="color: #c586c0;">${text}</span></div></div>`,
  'vscode-editor-data': JSON.stringify({ version: 1, mode }),
})

const toolbar = (page: Page) => page.getByRole('toolbar', { name: 'Formatting' })
const tool = (page: Page, name: string) => toolbar(page).getByRole('button', { name, exact: true })
const address = (page: Page) => page.getByRole('textbox', { name: 'Address of the link' })
const selected = (page: Page) => page.evaluate(() => getSelection()!.toString())

test.describe('Paste', () => {
  test('reads plain text as Markdown', async () => {
    await openToEdit(page, 'Before.\n\nAfter.\n')
    await caretAfter(page, 'Before.')
    await paste(page, { 'text/plain': '\n- one\n- [two](https://a.b)\n' })
    await expect(editor(page).locator('li')).toHaveText(['one', 'two'])
    expect(await save(page)).toBe('Before.\n\n- one\n- [two](https://a.b)\n\nAfter.\n')
  })

  test('keeps the signs of what is pasted after words', async () => {
    for (const text of ['# Title', '1. First', '> quoted', '- [ ] a\n- [x] b', '```js\nlet a\nlet b\n```', '<div>Raw</div>']) {
      await startAgain(page)
      await openToEdit(page, 'Example text here\n')
      await caretAfter(page, 'Example text here')
      await paste(page, { 'text/plain': text })
      expect(await save(page)).toBe(`Example text here\n\n${text}\n`)
    }
  })

  test('from a code editor is code, also in the properties, and one line is only words', async () => {
    await openToEdit(page, '---\na: 1\n---\n\nThe word here.\n')
    await caretAfter(page, '1')
    await paste(page, code('yaml', '\r\nb: 2'))
    await caretAfter(page, 'The ')
    await paste(page, code('typescript', 'use**Effect'))
    await caretAfter(page, 'here.')
    await paste(page, code('typescript', 'let a = 1\nlet b = 2'))
    await expect(editor(page).locator('.hljs-keyword')).toHaveText(['let', 'let'])
    expect(await save(page)).toBe(
      '---\na: 1\nb: 2\n---\n\nThe use**Effectword here.\n\n```typescript\nlet a = 1\nlet b = 2\n```\n',
    )
  })

  test('of Markdown from a code editor is read as Markdown', async () => {
    await openToEdit(page, 'Text\n')
    await caretAfter(page, 'Text')
    await paste(page, code('markdown', '## Head\n\n- one'))
    expect(await save(page)).toBe('Text\n\n## Head\n\n- one\n')
  })

  test('of rich text keeps what Markdown has', async () => {
    await openToEdit(page, 'Text\n')
    await caretAfter(page, 'Text')
    await page.keyboard.press('Enter')
    await paste(page, {
      'text/plain': 'not this',
      'text/html': `<meta charset='utf-8'><b style="font-weight:normal;" id="docs-internal-guid-1"><h2 dir="ltr"><span style="font-size:16pt;font-family:Arial;color:#ff0000;">Head</span></h2><p dir="ltr"><span style="font-weight:400;">Plain </span><span style="font-weight:700;color:#00f">bold</span><span style="font-style:italic"> soft</span> <a href="https://a.b"><span>link</span></a> <a href="javascript:alert(1)">bad</a></p><ul><li dir="ltr"><p dir="ltr"><span>one</span></p></li><li dir="ltr"><p dir="ltr"><span>two</span></p></li></ul><img src="https://a.b/c.png"></b><table><tbody><tr><td>a</td><td>b</td></tr><tr><td>c</td><td><b>d</b></td></tr></tbody></table>`,
    })
    expect(await save(page)).toBe(
      'Text\n\n## Head\n\nPlain **bold** *soft* [link](https://a.b) bad\n\n- one\n- two\n\n| a | b |\n| --- | --- |\n| c | **d** |\n',
    )
  })

  for (const words of [
    'The __init__ and __main__ methods',
    'keep _private and _id_ here',
    '2 * 3 * 4 and *args, **kwargs, *x*',
    '~~a~~ and `b` and ==c==',
    'Set package.name or System.in to v1.2.io and more',
  ])
    test(`of rich text leaves the signs in its words: ${words}`, async () => {
      await openToEdit(page, 'Start\n\nEnd\n')
      await caretAfter(page, 'Start')
      await page.keyboard.press('Enter')
      await paste(page, { 'text/html': `<p>${words} </p><p>${words}</p>`, 'text/plain': `${words}\n\n${words}` })
      const same = async () => {
        await expect(editor(page).locator('p').nth(1)).toHaveText(words)
        await expect(editor(page).locator('p').nth(2)).toHaveText(words)
        await expect(editor(page).locator('strong, em, s, code, a')).toHaveCount(0)
      }
      await same()
      await save(page)
      await button(page, 'Edit').click()
      await same()
    })

  // Enter makes a link of an address with https. Without one, Markdown reads `www.` as http.
  for (const [words, address, atTheEnd = address] of [
    ['go https://example.com/a_b_c now', 'https://example.com/a_b_c'],
    ['https://a.b/c&copy=1 x', 'https://a.b/c&copy=1'],
    ['my_own_page is at www.x.io/a_b', 'https://www.x.io/a_b', 'http://www.x.io/a_b'],
    ['see https://en.wikipedia.org/wiki/Foo_(bar)_baz.', 'https://en.wikipedia.org/wiki/Foo_(bar)_baz'],
    ['(https://a.b/~c/*d*/e_f_g)', 'https://a.b/~c/*d*/e_f_g'],
    ['ask first_last_name@a.co today', 'mailto:first_last_name@a.co'],
    ['Look!https://a.b/c_d_e now', 'https://a.b/c_d_e'],
    ['run http://localhost:3000/a_b_c', 'http://localhost:3000/a_b_c'],
    ['at https://münchen.de/a_b_c', 'https://münchen.de/a_b_c'],
    ['詳細はhttps://a.b/c_d_e', 'https://a.b/c_d_e'],
  ])
    test(`and typing keep an address as it is: ${words}`, async () => {
      await openToEdit(page, 'Start\n\nEnd\n')
      await caretAfter(page, 'Start')
      await page.keyboard.press('Enter')
      await paste(page, { 'text/html': `<p>${words.replace('&', '&amp;')}</p>`, 'text/plain': words })
      await page.keyboard.press('Enter')
      await page.keyboard.type(words)
      const saved = await save(page)
      expect(saved).toContain(address.replace('mailto:', ''))
      await button(page, 'Edit').click()
      for (const [i, href] of [address, atTheEnd].entries()) {
        await expect(editor(page).locator('p').nth(i + 1)).toHaveText(words)
        await expect(editor(page).locator('p').nth(i + 1).locator('a')).toHaveAttribute('href', href)
      }
      await caretAfter(page, 'End')
      await page.keyboard.type('!')
      expect(await save(page)).toBe(saved.replace('End', 'End!'))
    })

  test('of rich text makes a link of the name of a note', async () => {
    await openToEdit(page, 'See \n')
    await caretAfter(page, 'See')
    await page.keyboard.type(' ')
    await paste(page, { 'text/html': '<p>the <b>big</b> [[Note]] here</p>', 'text/plain': 'the big [[Note]] here' })
    await expect(editor(page).locator('.note-link')).toHaveText('Note')
    expect(await save(page)).toBe('See the **big** [[Note]] here\n')
  })

  test('with Shift is plain text, unchanged', async () => {
    await openToEdit(page, 'Text\n')
    await caretAfter(page, 'Text')
    // Without V, which would also paste what is on the clipboard of the computer.
    await page.keyboard.down('Shift')
    await paste(page, { 'text/plain': ' **a** https://a.b\n# b', 'text/html': '<b>c</b>' })
    await page.keyboard.up('Shift')
    await expect(editor(page).locator('p')).toHaveText(['Text **a** https://a.b', '# b'])
    await expect(editor(page).locator('strong, a, h1')).toHaveCount(0)
    await paste(page, { 'text/plain': '**now**' })
    await expect(editor(page).locator('strong')).toHaveText('now')
  })

  test('of an address over words makes them a link, if it is one that can be used', async () => {
    await openToEdit(page, 'See the docs and the rest.\n')
    await select(page, 'the docs')
    await paste(page, { 'text/plain': 'https://example.com/a' })
    await select(page, 'the rest')
    await paste(page, { 'text/plain': 'javascript:alert(1)' })
    await select(page, 'See')
    await paste(page, { 'text/plain': 'package.name' })
    expect(await save(page)).toBe('package.name [the docs](https://example.com/a) and javascript:alert(1).\n')
  })

  test('of all of a note with properties brings them as text', async () => {
    await openToEdit(page, '---\na: 1\n---\n\nOne.\n')
    await page.keyboard.press('ControlOrMeta+a')
    await page.keyboard.press('ControlOrMeta+c')
    await page.keyboard.press('ArrowRight')
    await page.keyboard.press('ControlOrMeta+v')
    await expect(editor(page).locator('pre[data-source=Properties]')).toHaveCount(1)
    await expect(editor(page).locator('pre[data-source=Markdown]')).toHaveText('---\na: 1\n---')
  })

  test('of what was cut brings back its links, also of a kind that nobody can type here', async () => {
    const text = 'A [call](tel:123), [chat](sms:123), [file](../a%20b.md "T") and [[Note|n]] here\n'
    await openToEdit(page, `${text}\nEnd\n`)
    await select(page, 'A ', 'here')
    await page.keyboard.press('ControlOrMeta+x')
    await caretAfter(page, 'End')
    await page.keyboard.press('ControlOrMeta+v')
    expect(await save(page)).toBe(`End${text}`)
  })

  test('of a file changes nothing and says so', async () => {
    await openToEdit(page, 'Text\n')
    await caretAfter(page, 'Text')
    await paste(page, {}, 'a.png')
    await expect(page.getByRole('status').filter({ hasText: 'Files cannot be added here yet.' })).toBeVisible()
    const kept = await editor(page).evaluate((el) => {
      const dataTransfer = new DataTransfer()
      dataTransfer.items.add(new File(['data'], 'a.png', { type: 'image/png' }))
      return el.dispatchEvent(new DragEvent('drop', { dataTransfer, bubbles: true, cancelable: true }))
    })
    expect(kept).toBe(false)
    await expect(editor(page)).toHaveText('Text')
    await expect(page.getByText('Files cannot be added here yet.')).toHaveCount(0, { timeout: 8000 })
  })
})

test('An address that is typed becomes a link, and the name of a file does not', async () => {
  await openToEdit(page, 'See\n')
  await caretAfter(page, 'See')
  await page.keyboard.type(' notes.md and example.com and run.sh or report.pdf now')
  expect(await save(page)).toBe('See notes.md and [example.com](https://example.com) and run.sh or report.pdf now\n')
})

test('Copy gives Markdown for more blocks, and only the words for a part of one', async () => {
  const copied = () => page.evaluate(() => navigator.clipboard.readText())
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'])
  await openToEdit(page, '## Head\n\nA `Vec<u8>` of 1. *soft* words\n\n* one\n* two\n\n| a | b |\n| - | - |\n| c | d |\n')
  await select(page, 'A ', 'soft')
  await page.keyboard.press('ControlOrMeta+c')
  expect(await copied()).toBe('A Vec<u8> of 1. soft')
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.press('ControlOrMeta+c')
  expect((await copied()).trim()).toBe('## Head\n\nA `Vec<u8>` of 1. *soft* words\n\n* one\n* two\n\n| a | b |\n| --- | --- |\n| c | d |')
})

test.describe('The toolbar', () => {
  test('stands beside selected text, and Escape closes it and keeps the selection', async () => {
    await openToEdit(page, 'First words\n\nSecond *words* here\n\n```\ncode\n```\n')
    await caretAfter(page, 'First')
    await expect(toolbar(page)).toHaveCount(0)
    const line = (await editor(page).getByText('Second').boundingBox())!
    await page.mouse.move(line.x + 60, line.y + 10)
    await page.mouse.down()
    await page.mouse.move(line.x + 3, line.y + 10, { steps: 4 })
    await expect.poll(() => selected(page)).not.toBe('')
    await expect(toolbar(page)).toHaveCount(0)
    await page.mouse.up()
    await expect(toolbar(page)).toBeVisible()
    const box = (await toolbar(page).boundingBox())!
    expect(box.y + box.height).toBeLessThanOrEqual(line.y)

    const words = await selected(page)
    await page.keyboard.press('Escape')
    await expect(toolbar(page)).toHaveCount(0)
    expect(await selected(page)).toBe(words)
    await expect(editor(page)).toBeFocused()
    await page.keyboard.press('Shift+ArrowRight')
    await expect(toolbar(page)).toBeVisible()
    await select(page, 'words', 'code')
    await expect(toolbar(page)).toHaveCount(0)
  })

  test('has bold by button and by keys, and marks what is on', async () => {
    await openToEdit(page, 'One two three\n')
    await select(page, 'two')
    await tool(page, 'Bold').click()
    await expect(tool(page, 'Bold')).toHaveAttribute('aria-pressed', 'true')
    await shots(page, 'markdown-toolbar')
    expect(await selected(page)).toBe('two')
    await tool(page, 'Strikethrough').click()
    await page.keyboard.press('ControlOrMeta+z')
    await expect(tool(page, 'Strikethrough')).toHaveAttribute('aria-pressed', 'false')
    await expect(tool(page, 'Bold')).toHaveAttribute('aria-pressed', 'true')
    await select(page, 'three')
    await page.keyboard.press('ControlOrMeta+i')
    expect(await save(page)).toBe('One **two** *three*\n')
  })

  test('turns text into another kind, with keys only', async () => {
    await openToEdit(page, 'Title\n\n*  odd   item\n\nLast\n')
    await select(page, 'Title')
    await page.keyboard.press('Tab')
    await expect(toolbar(page).getByRole('button', { name: /^Kind of text/ })).toBeFocused()
    await page.keyboard.press('Enter')
    await expect(toolbar(page).getByRole('button', { name: 'Text', exact: true })).toBeFocused()
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('Enter')
    await expect(editor(page)).toBeFocused()
    await expect(editor(page).getByRole('heading', { level: 2 })).toHaveText('Title')
    await expect(toolbar(page).getByRole('button', { name: 'Kind of text: Heading 2' })).toBeVisible()
    await select(page, 'Last')
    await toolbar(page).getByRole('button', { name: /^Kind of text/ }).click()
    await expect(toolbar(page).getByRole('button', { name: /^Kind of text/ })).toHaveAttribute('data-open', 'true')
    await page.keyboard.press('ArrowUp')
    await expect(toolbar(page).getByRole('button', { name: 'Code block' })).toBeFocused()
    await page.keyboard.press('ArrowDown')
    await expect(toolbar(page).getByRole('button', { name: 'Text', exact: true })).toBeFocused()
    await toolbar(page).getByRole('button', { name: 'To-do list' }).click()
    expect(await save(page)).toBe('## Title\n\n*  odd   item\n\n- [ ] Last\n')
  })

  test('never makes code of words, which would lose their links', async () => {
    await openToEdit(page, 'A [link](https://a.b)\n\nEnd\n')
    await select(page, 'link')
    await toolbar(page).getByRole('button', { name: /^Kind of text/ }).click()
    await toolbar(page).getByRole('button', { name: 'Code block' }).click()
    await page.keyboard.type('let a')
    expect(await save(page)).toBe('A [link](https://a.b)\n\n```\nlet a\n```\n\nEnd\n')
  })

  test('stays in a small pane', async () => {
    await page.setViewportSize({ width: 340, height: 700 })
    try {
      await page.getByRole('button', { name: 'Show files' }).click()
      await openToEdit(page, 'Some words at the end of a line\n')
      await select(page, 'line')
      const box = (await toolbar(page).boundingBox())!
      expect(box.x).toBeGreaterThanOrEqual(0)
      expect(box.x + box.width).toBeLessThanOrEqual(340)
    } finally {
      await page.setViewportSize({ width: 1440, height: 900 })
    }
  })
})

test.describe('A link', () => {
  test('is added, changed and removed with keys', async () => {
    await openToEdit(page, 'See the docs and [old](https://old.example "Title") there.\n')
    await select(page, 'the docs')
    await page.keyboard.press('ControlOrMeta+k')
    await expect(address(page)).toBeFocused()
    await expect(editor(page).locator('.md-link-range')).toHaveText('the docs')
    await page.keyboard.type('javascript:alert(1)')
    await page.keyboard.press('Enter')
    await expect(page.getByRole('alert').filter({ hasText: 'This kind of link cannot be used here.' })).toBeVisible()
    await shots(page, 'markdown-link')
    await page.keyboard.press('ControlOrMeta+a')
    await page.keyboard.type('example.com/docs')
    await expect(page.getByText('This kind of link')).toHaveCount(0)
    await page.keyboard.press('Enter')
    await expect(editor(page)).toBeFocused()
    expect(await selected(page)).toBe('the docs')

    await caretAfter(page, 'ol')
    await page.keyboard.press('ControlOrMeta+k')
    await expect(address(page)).toHaveValue('https://old.example')
    await page.keyboard.type('new.com')
    await page.keyboard.press('Enter')
    expect(await save(page)).toBe(
      'See [the docs](https://example.com/docs) and [old](https://new.com "Title") there.\n',
    )

    await button(page, 'Edit').click()
    await caretAfter(page, 'the do')
    await page.keyboard.press('ControlOrMeta+k')
    await page.keyboard.press('Backspace')
    await page.keyboard.press('Enter')
    await page.keyboard.type('X')
    expect(await save(page)).toBe('See the doXcs and [old](https://new.com "Title") there.\n')
  })

  test('stays as it is with Escape, or when its address does not change', async () => {
    const text = 'A [file](notes.md) and [app](obsidian://open) here\n'
    await openToEdit(page, text)
    for (const [words, key] of [['fi', 'Enter'], ['ap', 'Enter'], ['fi', 'Escape']]) {
      await caretAfter(page, words)
      await page.keyboard.press('ControlOrMeta+k')
      if (key === 'Escape') await page.keyboard.type('other')
      await page.keyboard.press(key)
      await expect(address(page)).toHaveCount(0)
      await expect(editor(page)).toBeFocused()
    }
    await expect(button(page, 'Save')).toBeDisabled()
  })

  test('closes when the text gets a click, and has a button to remove it', async () => {
    await openToEdit(page, 'A [link](https://a.b) here\n')
    await select(page, 'link')
    await tool(page, 'Link').click()
    await expect(address(page)).toBeFocused()
    await editor(page).getByText('here').click()
    await expect(address(page)).toHaveCount(0)
    await select(page, 'link')
    await expect(tool(page, 'Link')).toHaveAttribute('aria-pressed', 'true')
    await tool(page, 'Link').click()
    await page.getByRole('button', { name: 'Remove link' }).click()
    expect(await save(page)).toBe('A link here\n')
  })

  test('leaves the keys to Find anything where there are no words for one', async () => {
    await openToEdit(page, 'Some words\n')
    await caretAfter(page, 'Some')
    await page.keyboard.press('ControlOrMeta+k')
    await expect(page.getByRole('dialog', { name: 'Find anything' })).toBeVisible()
    await page.keyboard.press('Escape')
  })
})

test('In a sheet of Settings, Escape closes the innermost thing first', async () => {
  const folder = join(polvo.dataDir, 'space', 'skills', 'tidy')
  mkdirSync(folder, { recursive: true })
  writeFileSync(join(folder, 'SKILL.md'), '---\nname: tidy\ndescription: Test\n---\n\nBe careful.\n')
  await page.reload()
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByRole('button', { name: 'Skills', exact: true }).click()
  await page.getByRole('button', { name: /^tidy Test/ }).click()
  const text = page.getByRole('textbox', { name: 'Skill instructions' })
  await page.getByRole('button', { name: 'Expand editor' }).click()
  await text.getByText('Be careful.').dblclick()
  await tool(page, 'Bold').click()
  await expect(text.locator('strong')).toHaveCount(1)
  await shots(page, 'markdown-toolbar-in-sheet')
  await toolbar(page).getByRole('button', { name: /^Kind of text/ }).click()
  await page.keyboard.press('Escape')
  await expect(toolbar(page).getByRole('button', { name: 'Quote' })).toBeHidden()
  await expect(toolbar(page)).toBeVisible()
  await tool(page, 'Link').click()
  await expect(address(page)).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(address(page)).toHaveCount(0)
  await expect(toolbar(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(toolbar(page)).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Collapse editor' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('button', { name: 'Expand editor' })).toBeVisible()
  await expect(text).toBeVisible()
  await page.goto(polvo.url)
})

/** The editor of `note.md` on a phone. */
async function onPhone(browser: Browser, text: string) {
  const context = await browser.newContext({
    storageState: await page.context().storageState(),
    hasTouch: true,
    isMobile: true,
    viewport: { width: 390, height: 844 },
  })
  const phone = await context.newPage()
  writeFileSync(onDisk('note.md'), text)
  await phone.goto(polvo.url)
  await phone.getByRole('button', { name: 'Show files' }).tap()
  await phone.locator('.explorer').getByRole('button', { name: 'note.md', exact: true }).tap()
  await button(phone, 'Edit').tap()
  await expect(editor(phone)).toBeFocused()
  return phone
}

async function swipeRight(phone: Page, x: number, y: number) {
  const cdp = await phone.context().newCDPSession(phone)
  const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', at?: number) =>
    cdp.send('Input.dispatchTouchEvent', { type, touchPoints: at === undefined ? [] : [{ x: at, y }] })
  await touch('touchStart', x)
  for (let step = 1; step <= 10; step++) await touch('touchMove', x + step * 25)
  await touch('touchEnd')
}

test.describe('On a phone', () => {
  test('the buttons stand in a row at the lower edge, and a tap keeps the focus', async ({ browser }) => {
    const phone = await onPhone(browser, 'One two\n\n```\ncode\n```\n')
    const row = (await toolbar(phone).boundingBox())!
    expect(row.y + row.height).toBeCloseTo(844, 0)
    for (const each of await toolbar(phone).locator(':scope > button').all()) {
      const { x, width, height } = (await each.boundingBox())!
      expect(Math.min(width, height)).toBeGreaterThanOrEqual(40)
      expect(x + width).toBeLessThanOrEqual(390)
    }
    await select(phone, 'two')
    await expect(toolbar(phone)).toHaveCount(1)
    await tool(phone, 'Bold').tap()
    await expect(tool(phone, 'Bold')).toHaveAttribute('aria-pressed', 'true')
    await expect(editor(phone)).toBeFocused()
    await shots(phone, 'markdown-row')
    await tool(phone, 'Undo').tap()
    await expect(editor(phone).locator('strong')).toHaveCount(0)
    await caretAfter(phone, 'cod')
    for (const name of ['Bold', 'Link', 'Kind of text: Code block']) await expect(tool(phone, name)).toBeDisabled()
    await editor(phone).evaluate((el) => (el as HTMLElement).blur())
    await expect(toolbar(phone)).toHaveCount(0)
    await phone.context().close()
  })

  test('a link needs no selected words', async ({ browser }) => {
    const phone = await onPhone(browser, 'See \n')
    await caretAfter(phone, 'See')
    await phone.keyboard.type(' ')
    await tool(phone, 'Link').tap()
    await expect(address(phone)).toBeFocused()
    await phone.keyboard.type('example.com')
    await phone.keyboard.press('Enter')
    await expect(editor(phone)).toBeFocused()
    await phone.keyboard.type(' now')
    await button(phone, 'Save').tap()
    await expect(editor(phone)).toHaveCount(0)
    expect(read('note.md')).toBe('See [example.com](https://example.com) now\n')
    await phone.context().close()
  })

  test('a finger on the row moves no drawer, and one above the text does', async ({ browser }) => {
    const phone = await onPhone(browser, 'One\n')
    const open = phone.locator('.nav:not([inert])')
    const { y, height } = (await toolbar(phone).boundingBox())!
    await swipeRight(phone, 60, y + height / 2)
    await expect(open).toHaveCount(0)
    await editor(phone).evaluate((el) => (el as HTMLElement).blur())
    await caretAfter(phone, 'One')
    await swipeRight(phone, 60, 76)
    await expect(open).toHaveCount(1)
    await phone.context().close()
  })

  test('in a task the row takes the place of the field for a comment', async ({ browser }) => {
    const folder = join(polvo.dataDir, 'space', 'tasks', 'menu')
    mkdirSync(folder, { recursive: true })
    writeFileSync(join(folder, 'menu.md'), '---\nstatus: todo\norder: 1000\n---\n# Menu\n\nIt is wrong.\n')
    const phone = await onPhone(browser, 'One\n')
    await phone.goto(polvo.url)
    await phone.getByRole('button', { name: 'Open menu' }).tap()
    await phone.getByRole('button', { name: 'Tasks', exact: true }).first().tap()
    await phone.locator('.task-name', { hasText: 'Menu' }).tap()
    const comment = phone.getByRole('textbox', { name: 'Add a comment' })
    await comment.fill('Half a comment')
    await phone.getByRole('textbox', { name: 'Description' }).tap()
    await expect(toolbar(phone)).toBeVisible()
    await expect(comment).toBeHidden()
    await tool(phone, 'Link').tap()
    await expect(address(phone)).toBeFocused()
    await expect(comment).toBeHidden()
    await phone.keyboard.press('Escape')
    await expect(comment).toBeHidden()
    await phone.getByRole('textbox', { name: 'Description' }).evaluate((el) => (el as HTMLElement).blur())
    await expect(comment).toHaveValue('Half a comment')
    await expect(comment).toBeVisible()
    await phone.context().close()
  })
})
