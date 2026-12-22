import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import {
  button,
  caretAfter,
  editor,
  onPhone,
  openToEdit,
  pane,
  paste,
  read,
  save,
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
  ;({ polvo, page, stop } = await startProject(browser, 4292))
})
test.afterAll(() => stop?.())
test.beforeEach(() => startAgain(page))

const menu = (page: Page, name = 'Add a block') => page.getByRole('listbox', { name })
const rows = (page: Page, name?: string) => menu(page, name).getByRole('option')
const best = (page: Page, name?: string) => menu(page, name).locator('[data-highlight=true]')

const blockNames = [
  'Text', 'Heading 1', 'Heading 2', 'Heading 3', 'Bulleted list', 'Numbered list', 'To-do list', 'Quote', 'Code block', 'Table', 'Divider',
]

const grid = '| w |  |  |\n| --- | --- | --- |\n|  |  |  |\n|  |  |  |'

test.describe('The menu of blocks', () => {
  test('puts each block in the file with keys only', async () => {
    for (const [filter, saved] of [
      ['text', 'w'],
      ['h1', '# w'],
      ['h2', '## w'],
      ['h3', '### w'],
      ['bul', '- w'],
      ['num', '1. w'],
      ['todo', '- [ ] w'],
      ['quote', '> w'],
      ['code', '```\nw\n```'],
      ['table', grid],
      ['div', '---\n\nw'],
    ]) {
      await startAgain(page)
      await openToEdit(page, 'One\n\nLast\n')
      await caretAfter(page, 'One')
      await page.keyboard.press('Enter')
      await page.keyboard.type(`/${filter}`)
      await expect(best(page)).toHaveCount(1)
      await page.keyboard.press('Enter')
      await expect(menu(page)).toHaveCount(0)
      await page.keyboard.type('w')
      expect(await save(page), filter).toBe(`One\n\n${saved}\n\nLast\n`)
    }
  })

  test('moves with the arrows, tells the text which row it is, and closes with Escape', async () => {
    await openToEdit(page, 'One\n')
    await caretAfter(page, 'One')
    await page.keyboard.press('Enter')
    await page.keyboard.type('/')
    await expect(rows(page)).toHaveCount(11)
    await expect(best(page)).toHaveText('Text')
    await page.keyboard.press('ArrowUp')
    await expect(best(page)).toHaveText('Divider')
    await expect(best(page)).toBeInViewport()
    await expect(editor(page)).toHaveAttribute('aria-activedescendant', (await best(page).getAttribute('id'))!)
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('ArrowDown')
    await expect(best(page)).toHaveText('Heading 1')
    await shots(page, 'markdown-block-menu')
    await page.keyboard.press('Escape')
    await expect(menu(page)).toHaveCount(0)
    await expect(editor(page)).toBeFocused()
    await expect(editor(page)).not.toHaveAttribute('aria-activedescendant')
    await page.keyboard.type('h1')
    await page.keyboard.press('Backspace')
    await page.keyboard.press('Backspace')
    await expect(menu(page)).toHaveCount(0)
    await page.keyboard.type('h1')
    await expect(menu(page)).toHaveCount(0)
    expect(await save(page)).toBe('One\n\n/h1\n')
  })

  test('leaves paths, words and text that was there alone', async () => {
    await openToEdit(page, 'Run /code\n')
    await caretAfter(page, 'Run /cod')
    await page.keyboard.press('ArrowRight')
    await expect(menu(page)).toHaveCount(0)
    await page.keyboard.press('Enter')
    await page.keyboard.type('/usr/bin')
    await expect(menu(page)).toHaveCount(0)
    await page.keyboard.press('Enter')
    await page.keyboard.type('and/or')
    await expect(menu(page)).toHaveCount(0)
    expect(await save(page)).toBe('Run /code\n\n/usr/bin\n\nand/or\n')
  })

  test('follows the keys while the mouse rests on it', async () => {
    await openToEdit(page, 'One\n')
    await caretAfter(page, 'One')
    await page.keyboard.press('Enter')
    await page.keyboard.type('/')
    const { x, y } = (await rows(page).nth(1).boundingBox())!
    await page.keyboard.press('Escape')
    await page.keyboard.press('Backspace')
    await page.mouse.move(x + 20, y + 10)
    await page.keyboard.type('/')
    for (const name of blockNames.slice(1)) {
      await page.keyboard.press('ArrowDown')
      // The browser tells the list about the mouse a moment after it scrolls.
      await page.waitForTimeout(150)
      await expect(best(page)).toHaveText(name)
    }
    await page.mouse.move(x + 25, y + 12)
    await expect(best(page)).not.toHaveText('Divider')
  })

  test('does not open for a sign that is pasted, and closes when the caret moves', async () => {
    await openToEdit(page, 'Run\n')
    await caretAfter(page, 'Run')
    await paste(page, { 'text/plain': ' cd /' })
    await expect(editor(page).locator('p').first()).toHaveText('Run cd /')
    await expect(menu(page)).toHaveCount(0)
    await page.keyboard.press('Enter')
    await page.keyboard.type('/head')
    await expect(best(page)).toHaveText('Heading 1')
    await page.keyboard.press('ArrowLeft')
    await page.keyboard.press('ArrowLeft')
    await expect(menu(page)).toHaveCount(0)
    await page.keyboard.press('Enter')
    expect(await save(page)).toBe('Run cd /\n\n/he\n\nad\n')
  })

  test('works with the mouse, and one Undo brings back what was typed', async () => {
    await openToEdit(page, 'One\n')
    await caretAfter(page, 'One')
    await page.keyboard.type(' /')
    await rows(page).filter({ hasText: 'Table' }).click()
    await expect(editor(page).locator('table')).toHaveCount(1)
    await expect(editor(page)).toBeFocused()
    await page.keyboard.press('ControlOrMeta+z')
    await expect(editor(page).locator('table')).toHaveCount(0)
    await expect(editor(page).locator('p').first()).toHaveText('One /')
    await expect(menu(page)).toHaveCount(0)
    await page.keyboard.press('Backspace')
    await page.keyboard.type('/')
    await expect(menu(page)).toHaveCount(1)
    await button(page, 'Save').focus()
    await expect(menu(page)).toHaveCount(0)
  })

  test('stands above the caret at the end of the pane, and does not jump while it gets shorter', async () => {
    await openToEdit(page, `${Array.from({ length: 60 }, (_, i) => `Line ${i}`).join('\n\n')}\n`)
    await caretAfter(page, 'Line 59')
    await page.keyboard.press('Enter')
    await page.keyboard.type('/')
    const caret = (await editor(page).locator('p').last().boundingBox())!
    const bottom = async () => {
      const { y, height } = (await menu(page).boundingBox())!
      return y + height
    }
    await expect.poll(bottom).toBeLessThanOrEqual(caret.y)
    await page.keyboard.type('h')
    await expect.poll(bottom).toBeLessThanOrEqual(caret.y)
    await expect.poll(bottom).toBeGreaterThan(caret.y - 24)
  })

  test('in a sheet of Settings, Escape closes only the menu', async () => {
    const folder = join(polvo.dataDir, 'space', 'skills', 'tidy')
    mkdirSync(folder, { recursive: true })
    writeFileSync(join(folder, 'SKILL.md'), '---\nname: tidy\ndescription: Test\n---\n\nBe careful.\n')
    await page.reload()
    await page.getByRole('button', { name: 'Settings', exact: true }).click()
    await page.getByRole('button', { name: 'Skills', exact: true }).click()
    await page.getByRole('button', { name: /^tidy Test/ }).click()
    const text = page.getByRole('textbox', { name: 'Skill instructions' })
    await text.getByText('Be careful.').click()
    await page.keyboard.press('End')
    await page.keyboard.press('Enter')
    await page.keyboard.type('/')
    await expect(menu(page)).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(menu(page)).toHaveCount(0)
    await expect(text).toBeVisible()
    await page.keyboard.press('Backspace')
    await page.keyboard.type('/h2')
    await page.keyboard.press('Enter')
    await expect(text.locator('h2')).toHaveCount(1)
    await page.goto(polvo.url)
  })
})

test.describe('The menu of notes', () => {
  const wiki = (name: string) => join(polvo.dataDir, 'space', 'wiki', name)
  const notes = (page: Page) => menu(page, 'Link a note')

  test('writes a link that leads to the note', async () => {
    mkdirSync(wiki('product'), { recursive: true })
    for (const [name, text] of [
      ['Start.md', 'See\n'],
      ['Costs.md', '# Costs\n\nAll of them.\n'],
      ['product/Costs.md', '# Costs of the product\n\nOnly these.\n'],
      ['product/Rivals.md', '# Rivals\n'],
    ])
      writeFileSync(wiki(name), text)
    await page.reload()
    await page.locator('.explorer').getByRole('button', { name: 'Start.md', exact: true }).click()
    await button(page, 'Edit', 'Start.md').click()
    const text = editor(page, 'Start.md')
    await text.getByText('See').click()
    await page.keyboard.press('End')
    await page.keyboard.type(' [[co')
    await expect(rows(page, 'Link a note')).toHaveText(['Costs', 'Costsproduct'])
    await shots(page, 'markdown-note-menu')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('Enter')
    await expect(notes(page)).toHaveCount(0)
    await page.keyboard.type(' and [[riv')
    await page.keyboard.press('Tab')
    await page.keyboard.type('.')
    await button(page, 'Save', 'Start.md').click()
    await expect(text).toHaveCount(0)
    expect(readFileSync(wiki('Start.md'), 'utf8')).toBe('See [[product/Costs]] and [[Rivals]].\n')
    await pane(page, 'Start.md').getByRole('button', { name: 'product/Costs' }).first().click()
    await expect(page.getByText('Only these.')).toBeVisible()
  })

  test('leaves the keys to the menu of blocks when no note fits', async () => {
    writeFileSync(wiki('Plan.md'), 'See\n')
    await page.reload()
    await page.locator('.explorer').getByRole('button', { name: 'Plan.md', exact: true }).click()
    await button(page, 'Edit', 'Plan.md').click()
    const text = editor(page, 'Plan.md')
    await text.getByText('See').click()
    await page.keyboard.press('End')
    await page.keyboard.type(' [[team /h1')
    await expect(best(page)).toHaveText('Heading 1')
    await page.keyboard.press('Enter')
    await expect(text.locator('h1')).toHaveText('See [[team')
    await button(page, 'Save', 'Plan.md').click()
    await expect(text).toHaveCount(0)
  })

  test('is only for notes of the wiki', async () => {
    await openToEdit(page, 'See\n')
    await caretAfter(page, 'See')
    await page.keyboard.type(' [[co')
    await expect(notes(page)).toHaveCount(0)
    await page.keyboard.press('Enter')
    expect(await save(page)).toContain('See [[co')
  })
})

for (const width of [390, 320])
  test(`On a phone of ${width} px, + opens the menu above the row and writes nothing`, async ({ browser }) => {
    const phone = await onPhone(browser, page, 'One\n\n| a |\n| --- |\n| b |\n\n```\ncode\n```\n', width)
    await caretAfter(phone, 'One')
    const add = tool(phone, 'Add a block')
    await add.tap()
    await expect(menu(phone)).toBeVisible()
    await expect(editor(phone)).toBeFocused()
    await expect(editor(phone).locator('p').first()).toHaveText('One')
    const list = (await menu(phone).boundingBox())!
    expect(list.y + list.height).toBeLessThanOrEqual((await toolbar(phone).boundingBox())!.y)
    expect(list.x + list.width).toBeLessThanOrEqual(width)
    for (const row of await rows(phone).all()) expect((await row.boundingBox())!.height).toBeGreaterThanOrEqual(40)
    if (width === 390) await shots(phone, 'markdown-block-menu-phone')
    await add.tap()
    await expect(menu(phone)).toHaveCount(0)
    await add.tap()
    await rows(phone).filter({ hasText: 'Quote' }).tap()
    await expect(menu(phone)).toHaveCount(0)
    await caretAfter(phone, 'b')
    await expect(add).toBeDisabled()
    await phone.keyboard.type(' /')
    await expect(menu(phone)).toHaveCount(0)
    await caretAfter(phone, 'cod')
    await expect(add).toBeDisabled()
    await button(phone, 'Save').tap()
    await expect(editor(phone)).toHaveCount(0)
    expect(read('note.md')).toBe('> One\n\n| a |\n| --- |\n| b / |\n\n```\ncode\n```\n')
    await phone.context().close()
  })
