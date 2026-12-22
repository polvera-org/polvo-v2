import { expect, test, type Page } from '@playwright/test'
import { caretAfter, editor, openToEdit, paste, save, select, startAgain, startProject } from './markdownEditor'

let page: Page
let stop: (() => Promise<void>) | undefined

test.beforeAll(async ({ browser }) => {
  ;({ page, stop } = await startProject(browser, 4290))
})
test.afterAll(() => stop?.())
test.beforeEach(() => startAgain(page))

const code = (mode: string, text: string) => ({
  'text/plain': text,
  'text/html': `<div style="color: #d4d4d4;font-family: Menlo;white-space: pre;"><div><span style="color: #c586c0;">${text}</span></div></div>`,
  'vscode-editor-data': JSON.stringify({ version: 1, mode }),
})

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

  test('with Shift is plain text, unchanged', async () => {
    await openToEdit(page, 'Text\n')
    await caretAfter(page, 'Text')
    for (const key of ['ControlOrMeta', 'Shift', 'v']) await page.keyboard.down(key)
    await paste(page, { 'text/plain': ' **a** https://a.b\n# b', 'text/html': '<b>c</b>' })
    for (const key of ['v', 'Shift', 'ControlOrMeta']) await page.keyboard.up(key)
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
    expect(await save(page)).toBe('See [the docs](https://example.com/a) and javascript:alert(1).\n')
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
