import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import {
  button,
  caretAfter,
  editor,
  onDisk,
  onPhone,
  openToEdit,
  pane,
  read,
  save,
  select,
  startAgain,
  startProject,
  tool,
  toolbar,
} from './markdownEditor'
import { shots, type Polvo } from './polvo'

let polvo: Polvo
let page: Page
let stop: (() => Promise<void>) | undefined

test.beforeAll(async ({ browser }) => {
  ;({ polvo, page, stop } = await startProject(browser, 4293))
})
test.afterAll(() => stop?.())
test.beforeEach(() => startAgain(page))

const box = (page: Page) => page.locator('.md-handle')
const handle = (page: Page) => box(page).getByRole('button', { name: 'Block', exact: true })
const action = (page: Page, name: string) => box(page).getByRole('button', { name, exact: true })
const line = (page: Page) => page.locator('.md-drop-line')
const block = (page: Page, index: number) => editor(page).locator(`:scope > :nth-child(${index + 1})`)

/** Brings the handle beside a block, as the mouse does. */
async function pointAt(page: Page, index: number) {
  const { x, y, height } = (await block(page, index).boundingBox())!
  await page.mouse.move(x + 60, y + height / 2)
  await page.mouse.move(x + 50, y + height / 2)
  await expect(box(page)).toHaveAttribute('data-shown', 'true')
}

/** Drags the handle to a height on the page, with the line in sight. */
async function dragTo(page: Page, y: number, x?: number) {
  const from = (await handle(page).boundingBox())!
  await page.mouse.move(from.x + 9, from.y + 12)
  await page.mouse.down()
  await page.mouse.move(from.x + 14, from.y + 18, { steps: 3 })
  await page.mouse.move(x ?? from.x + 60, y, { steps: 5 })
  await page.mouse.move(x ?? from.x + 61, y)
}

const kinds =
  '---\na: 1\n---\n\n# One\n\n## Two\n\n### Three\n\nWords and [[Note]]\n\n- [ ] do\n\n1. first\n2. second\n\n> quoted\n\n```js\nlet a\n```\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n<div>raw</div>\n\n---\n\nLast\n'

test('The handle stands at the first line of every kind of block, and never over text', async () => {
  await openToEdit(page, kinds)
  const before = await editor(page).evaluate((el: HTMLElement) => el.innerText)
  const count = await editor(page).locator(':scope > *').count()
  for (let i = 1; i < count; i++) {
    await pointAt(page, i)
    const found = await block(page, i).evaluate((el) => {
      const words = document.createTreeWalker(el, NodeFilter.SHOW_TEXT, (node) =>
        node.textContent!.trim() && !node.parentElement!.closest('.md-bar') ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT,
      )
      const range = document.createRange()
      const text = words.nextNode()
      range.selectNode(text ?? el)
      const { top, bottom } = range.getBoundingClientRect()
      return { middle: (top + bottom) / 2, left: el.getBoundingClientRect().left }
    })
    const { x, y, width, height } = (await handle(page).boundingBox())!
    expect(Math.abs(y + height / 2 - found.middle), `block ${i}`).toBeLessThanOrEqual(1.5)
    expect(x + width).toBeLessThanOrEqual(found.left)
    expect(x).toBeGreaterThanOrEqual((await pane(page, 'note.md').boundingBox())!.x)
  }
  expect(await editor(page).evaluate((el: HTMLElement) => el.innerText)).toBe(before)
  const { x, y } = (await block(page, 0).boundingBox())!
  await page.mouse.move(x + 40, y + 20)
  await expect(box(page)).not.toHaveAttribute('data-shown')
})

test('It hides while typing, and is there again when the mouse moves', async () => {
  await openToEdit(page, 'One\n\nTwo\n')
  await caretAfter(page, 'One')
  await pointAt(page, 1)
  await page.keyboard.type('x')
  await expect(box(page)).not.toHaveAttribute('data-shown')
  await pointAt(page, 0)
})

test('A drag moves the block to the line, in its own text, with one Undo', async () => {
  const text = 'First\n\n|x|y|\n|-|-:|\n|1|2|\n\n\n* _a_\n*  b\n\nLast __one__\n'
  await openToEdit(page, text)
  await pointAt(page, 3)
  const table = (await block(page, 1).boundingBox())!
  await dragTo(page, table.y + 4)
  await expect(line(page)).toBeVisible()
  const first = (await block(page, 0).boundingBox())!
  const at = (await line(page).boundingBox())!
  expect(at.y).toBeGreaterThan(first.y + first.height - 1)
  expect(at.y + at.height).toBeLessThan(table.y + 1)
  // The line is for a height. From left to right it stays.
  await page.mouse.move(table.x + 300, table.y + 4, { steps: 4 })
  expect((await line(page).boundingBox())!.y).toBe(at.y)
  await page.mouse.up()
  await expect(line(page)).toHaveCount(0)
  await expect(block(page, 1)).toHaveText('Last one')
  await expect(editor(page)).toBeFocused()
  await page.keyboard.press('ControlOrMeta+z')
  await expect(block(page, 3)).toHaveText('Last one')
  await expect(button(page, 'Save')).toBeDisabled()
  await page.keyboard.press('ControlOrMeta+Shift+z')
  expect(await save(page)).toBe('First\n\nLast __one__\n\n|x|y|\n|-|-:|\n|1|2|\n\n\n* _a_\n*  b\n')
})

test('A drag to the middle of a list, to its own place or with Escape changes nothing', async () => {
  await openToEdit(page, '---\na: 1\n---\n\nOne\n\n- a\n- b\n- c\n- d\n')
  await pointAt(page, 1)
  const own = (await block(page, 1).boundingBox())!
  await dragTo(page, own.y + own.height + 8)
  await expect(line(page)).toHaveCount(0)
  await page.mouse.up()
  // Above the properties there is no place.
  await pointAt(page, 1)
  await dragTo(page, (await block(page, 0).boundingBox())!.y + 2)
  await expect(line(page)).toHaveCount(0)
  await page.mouse.up()
  await pointAt(page, 1)
  const list = (await block(page, 2).boundingBox())!
  await dragTo(page, list.y + list.height - 30)
  await expect(line(page)).toBeVisible()
  expect((await line(page).boundingBox())!.y).toBeGreaterThan(list.y + list.height - 2)
  await page.keyboard.press('Escape')
  await page.mouse.up()
  await expect(line(page)).toHaveCount(0)
  await expect(button(page, 'Save')).toBeDisabled()
})

test('A block that is dropped on another pane or in a chat changes nothing', async () => {
  await openToEdit(page, 'One\n\nTwo\n')
  await pointAt(page, 1)
  const composer = page.locator('.side-list, .explorer').first()
  const { x, y } = (await composer.boundingBox())!
  await dragTo(page, y + 60, x + 20)
  await expect(line(page)).toHaveCount(0)
  await page.mouse.up()
  await expect(button(page, 'Save')).toBeDisabled()
  await expect(pane(page, 'note.md')).toBeVisible()
  expect(read('note.md')).toBe('One\n\nTwo\n')
})

test('A click opens the actions, and each is one Undo', async () => {
  const text = 'One\n\n|x|\n|-|\n|1|\n\nTwo\n'
  await openToEdit(page, text)
  for (const [name, saved] of [
    ['Duplicate', 'One\n\n|x|\n|-|\n|1|\n\n|x|\n|-|\n|1|\n\nTwo'],
    ['Move up', '|x|\n|-|\n|1|\n\nOne\n\nTwo'],
    ['Move down', 'One\n\nTwo\n\n|x|\n|-|\n|1|'],
    ['Delete', 'One\n\nTwo'],
  ]) {
    await startAgain(page)
    await openToEdit(page, text)
    await pointAt(page, 1)
    await handle(page).click()
    await action(page, name).click()
    await expect(editor(page)).toBeFocused()
    await page.keyboard.press('ControlOrMeta+z')
    await expect(button(page, 'Save')).toBeDisabled()
    await page.keyboard.press('ControlOrMeta+Shift+z')
    expect(await save(page), name).toBe(`${saved}\n`)
  }
})

test('A copy of a list beside another list stays a list of its own', async () => {
  await openToEdit(page, 'Text\n\n- a\n- b\n\n* [ ] todo one\n* [ ] todo two\n\nEnd\n')
  await pointAt(page, 1)
  await handle(page).click()
  await action(page, 'Duplicate').click()
  expect(await save(page)).toBe('Text\n\n- a\n- b\n\n* a\n* b\n\n- [ ] todo one\n- [ ] todo two\n\nEnd\n')
  await button(page, 'Edit').click()
  await expect(editor(page).locator(':scope > ul')).toHaveCount(3)
})

test('When all below the properties goes, what is typed next stands below them', async () => {
  for (const [text, remove] of [
    ['Only\n', () => action(page, 'Delete').click()],
    ['Only\n', () => page.keyboard.press('Backspace')],
    ['Only\n', () => page.keyboard.press('ControlOrMeta+x')],
    ['---\n', () => page.keyboard.press('Backspace')],
  ] as const) {
    await startAgain(page)
    await openToEdit(page, `---\na: 1\n---\n\n${text}`)
    await pointAt(page, 1)
    await handle(page).click()
    await expect(action(page, 'Delete')).toBeVisible()
    await remove()
    await page.keyboard.type('n')
    expect(await save(page)).toBe('---\na: 1\n---\n\nn\n')
  }
  await startAgain(page)
  await openToEdit(page, '---\na: 1\n---\n\nOne\n')
  await caretAfter(page, 'One')
  for (let i = 0; i < 5; i++) await page.keyboard.press('Backspace')
  await page.keyboard.type('n')
  expect(await save(page)).toBe('---\na: 1\n---\n\nn\n')
})

test('The toolbar is not in the way of selected text that is dragged', async () => {
  await openToEdit(page, 'One\n\nTwo words\n\nThree\n')
  await select(page, 'words')
  await expect(toolbar(page)).toBeVisible()
  const { x, y } = await page.evaluate(() => getSelection()!.getRangeAt(0).getBoundingClientRect().toJSON())
  await page.mouse.move(x + 8, y + 8)
  await page.mouse.down()
  // Without a short hold, the browser selects anew instead of dragging.
  await page.waitForTimeout(300)
  await page.mouse.move(x + 14, y + 2, { steps: 3 })
  const one = (await block(page, 0).boundingBox())!
  await page.mouse.move(one.x + 1, one.y + one.height / 2, { steps: 5 })
  await expect(toolbar(page)).toHaveCount(0)
  await page.mouse.up()
  await expect(block(page, 0)).toHaveText('wordsOne')
})

test('A click selects the block, and what is typed after an action does not take its place', async () => {
  await openToEdit(page, 'One\n\nTwo\n')
  await pointAt(page, 1)
  await handle(page).click()
  await expect(block(page, 1)).toHaveClass(/ProseMirror-selectednode/)
  await shots(page, 'markdown-block-actions')
  await expect(action(page, 'Move down')).toBeDisabled()
  await action(page, 'Move up').click()
  await page.keyboard.type('x')
  expect(await save(page)).toBe('xTwo\n\nOne\n')
})

test('Add block below opens the menu of blocks and writes nothing', async () => {
  await openToEdit(page, 'One\n\nTwo\n')
  await pointAt(page, 0)
  await handle(page).click()
  await action(page, 'Add block below').click()
  const menu = page.getByRole('listbox', { name: 'Add a block' })
  await expect(menu).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(menu).toHaveCount(0)
  await expect(button(page, 'Save')).toBeDisabled()
  await pointAt(page, 1)
  await handle(page).click()
  await action(page, 'Add block below').click()
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  await page.keyboard.type('Head')
  expect(await save(page)).toBe('One\n\n# Head\n\nTwo\n')
})

test('All of it works with keys', async () => {
  await openToEdit(page, 'One\n\nTwo\n\nThree\n')
  await caretAfter(page, 'Three')
  await page.keyboard.press('Alt+Shift+ArrowUp')
  await expect(block(page, 1)).toHaveText('Three')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Tab')
  await expect(handle(page)).toBeFocused()
  const middle = async (of: { y: number; height: number } | null) => of!.y + of!.height / 2
  expect(Math.abs((await middle(await handle(page).boundingBox())) - (await middle(await block(page, 1).boundingBox())))).toBeLessThan(2)
  await page.keyboard.press('Enter')
  await expect(action(page, 'Add block below')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(action(page, 'Delete')).toBeHidden()
  await expect(editor(page)).toBeFocused()
  await page.keyboard.press('Escape')
  await page.keyboard.press('Tab')
  await page.keyboard.press('Enter')
  await expect(action(page, 'Add block below')).toBeFocused()
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press('Enter')
  await expect(editor(page)).toBeFocused()
  expect(await save(page)).toBe('One\n\nTwo\n')
})

test('The handle stays at its block when the window gets another width, and Undo can take the block away', async () => {
  await openToEdit(page, 'One\n\nTwo\n')
  await pointAt(page, 1)
  await handle(page).click()
  const { width, height } = page.viewportSize()!
  await page.setViewportSize({ width: 800, height })
  const gap = async () => (await block(page, 1).boundingBox())!.x - (await handle(page).boundingBox())!.x
  await expect.poll(gap).toBeGreaterThan(17)
  expect(await gap()).toBeLessThan(24)
  await page.setViewportSize({ width, height })
  await action(page, 'Duplicate').click()
  await pointAt(page, 2)
  await page.keyboard.press('ControlOrMeta+z')
  await expect(block(page, 2)).toHaveCount(0)
  await expect(editor(page)).toHaveText('OneTwo')
})

test('In a note of 200 blocks the page scrolls at the edge, and the block lands on the line', async () => {
  await openToEdit(page, `${Array.from({ length: 200 }, (_, i) => (i % 10 ? `Line ${i}` : `## Part ${i}`)).join('\n\n')}\n`)
  await pointAt(page, 1)
  const room = (await pane(page, 'note.md').locator('.pv-content-scroll').boundingBox())!
  await dragTo(page, room.y + room.height - 8)
  const scroller = pane(page, 'note.md').locator('.pv-content-scroll')
  for (let i = 0; i < 40; i++) {
    await page.mouse.move(room.x + 100 + (i % 2), room.y + room.height - 8)
    await page.waitForTimeout(40)
  }
  expect(await scroller.evaluate((el) => el.scrollTop)).toBeGreaterThan(100)
  await page.mouse.move(room.x + 100, room.y + room.height / 2, { steps: 3 })
  await page.waitForTimeout(300)
  await page.mouse.move(room.x + 101, room.y + room.height / 2)
  const y = (await line(page).boundingBox())!.y
  await page.mouse.up()
  const landed = (await editor(page).locator(':scope > p', { hasText: /^Line 1$/ }).boundingBox())!
  expect(landed.y).toBeLessThanOrEqual(y + 12)
  expect(landed.y + landed.height).toBeGreaterThanOrEqual(y - 26)
})

test('In a pane of 320 px the handle has room, and nothing moves when you choose Edit', async ({ browser }) => {
  // A window of a computer, so with a mouse.
  const small = await (
    await browser.newContext({ storageState: await page.context().storageState(), viewport: { width: 320, height: 800 } })
  ).newPage()
  writeFileSync(onDisk('note.md'), 'One\n\n# Two\n')
  await small.goto(polvo.url)
  await small.getByRole('button', { name: 'Show files' }).click()
  await small.locator('.explorer').getByRole('button', { name: 'note.md', exact: true }).click()
  const words = pane(small, 'note.md').getByText('Two')
  const before = await words.boundingBox()
  await button(small, 'Edit').click()
  await expect(editor(small)).toBeVisible()
  expect(await words.boundingBox()).toEqual(before)
  await pointAt(small, 1)
  const { x, width } = (await handle(small).boundingBox())!
  expect(x).toBeGreaterThanOrEqual(0)
  expect(x + width).toBeLessThanOrEqual(before!.x)
  await small.context().close()
})

test('In Settings there is no handle, and Alt Shift and an arrow move a block', async () => {
  const folder = join(polvo.dataDir, 'space', 'skills', 'tidy')
  mkdirSync(folder, { recursive: true })
  writeFileSync(join(folder, 'SKILL.md'), '---\nname: tidy\ndescription: Test\n---\n\nBe careful.\n\nThen go.\n')
  await page.reload()
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByRole('button', { name: 'Skills', exact: true }).click()
  await page.getByRole('button', { name: /^tidy Test/ }).click()
  const text = page.getByRole('textbox', { name: 'Skill instructions' })
  await text.getByText('Then go.').click()
  await expect(box(page)).toBeHidden()
  await page.keyboard.press('Alt+Shift+ArrowUp')
  await expect(text.locator('p')).toHaveText(['Then go.', 'Be careful.'])
  await page.goto(polvo.url)
})

test('On a phone the row has the same actions, and there is no handle', async ({ browser }) => {
  const phone = await onPhone(browser, page, '---\na: 1\n---\n\nOne\n\n|x|\n|-|\n|1|\n')
  await expect(box(phone)).toHaveCount(0)
  await caretAfter(phone, '1')
  const more = tool(phone, 'Block')
  await expect(more).toBeDisabled()
  await caretAfter(phone, 'One')
  await expect(more).toBeEnabled()
  await more.tap()
  await expect(toolbar(phone).getByRole('button', { name: 'Move up' })).toBeDisabled()
  await shots(phone, 'markdown-block-actions-phone')
  await toolbar(phone).getByRole('button', { name: 'Move down' }).tap()
  await expect(editor(phone)).toBeFocused()
  await phone.keyboard.type('!')
  await button(phone, 'Save').tap()
  await expect(editor(phone)).toHaveCount(0)
  expect(read('note.md')).toBe('---\na: 1\n---\n\n|x|\n|-|\n|1|\n\nOne!\n')
  await phone.context().close()
})
