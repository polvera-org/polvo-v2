import { Editor, Extension } from '@tiptap/core'
import { undo } from '@tiptap/pm/history'
import { describe, expect, it } from 'vitest'
import { blockChoices, putBlock } from './blockKinds'
import { openMarkdown, saveMarkdown } from './markdownDocument'
import { markdownExtensions } from './markdownExtensions'
import { putNoteLink } from './noteLink'
import { bestFirst, matchAt } from './suggest'

const noFocus = Extension.create({ name: 'noFocus', priority: 1, addCommands: () => ({ focus: () => () => true }) })

/** The editor without a screen. The caret is where `^` stands in the text. */
function edit(text: string) {
  const file = openMarkdown(text.replace('^', ''))
  const marked = openMarkdown(text)
  const editor = new Editor({ element: null, content: marked.content, extensions: [...markdownExtensions, noFocus] })
  let caret = 0
  editor.state.doc.descendants((node, pos) => {
    if (node.isText && node.text!.includes('^')) caret = pos + node.text!.indexOf('^')
  })
  editor.commands.setContent(file.content)
  editor.view.updateState(editor.state.reconfigure({ plugins: editor.extensionManager.plugins }))
  editor.commands.setTextSelection(caret)
  const originals = editor.state.doc
  return {
    editor,
    type: (words: string) => editor.view.dispatch(editor.state.tr.insertText(words)),
    save: () => saveMarkdown(editor.state.doc, file, originals),
  }
}

const query = (text: string, typed: string, sign: '/' | '[[' = '/') => {
  const { editor, type } = edit(text)
  type(typed)
  return matchAt(editor.state, sign)?.query ?? null
}

describe('the text before the caret', () => {
  it.each([
    ['in an empty block', 'A\n\n- ^x', '/', ''],
    ['with a filter', '^', '/tab', 'tab'],
    ['after a space', 'Words ^', ' /h1', 'h1'],
    ['after a line break', 'One\n^two', '/', ''],
    ['with text behind it', '^words', '/q', 'q'],
    ['inside a word', 'and^', '/or', null],
    ['in an address', '', 'https://a.b/c', null],
    ['after a second slash', '^', '/usr/bin', 'usr/bin'],
    ['after a space behind it', '^', '/usr is', null],
    ['in code', '```\n^\n```', '/', null],
    ['in words of code', 'Some `co ^de`', '/', null],
    ['in a table', '| a |\n| --- |\n| x ^ |', ' /', null],
    ['in a source block', '<div>\n^\n</div>', '/', null],
  ])('%s', (_, text, typed, found) => expect(query(text, typed)).toBe(found))

  it.each([
    ['at the start', '^', '[[', ''],
    ['inside a word', 'see^', '[[Two words', 'Two words'],
    ['when it is closed', '^', '[[a]] b', null],
    ['with one bracket', '^', '[a', null],
    ['in code', '```\n^\n```', '[[', null],
    ['in a table', '| a |\n| --- |\n| x ^ |', '[[', null],
  ])('of a note link, %s', (_, text, typed, found) => expect(query(text, typed, '[[')).toBe(found))
})

describe('the best match', () => {
  const names = (query: string) => bestFirst(blockChoices.map((kind) => ({ ...kind, label: kind.name })), query).map(({ name }) => name)
  it.each([
    ['', blockChoices.map(({ name }) => name)],
    ['H2', ['Heading 2']],
    ['title', ['Heading 1', 'Heading 2', 'Heading 3']],
    ['ta', ['Table', 'To-do list']],
    ['checkbox', ['To-do list']],
    ['todo', ['To-do list']],
    ['ol', ['Numbered list']],
    ['code', ['Code block']],
    ['hr', ['Divider']],
    ['line', ['Divider']],
    ['paragraph', ['Text']],
    ['usr', []],
  ])('for %j', (query, found) => expect(names(query)).toEqual(found))

  it('starts with the words, then has a word that does, then holds them', () => {
    const rows = ['Discount', 'My costs', 'Costs', 'product/cost'].map((label) => ({ label }))
    expect(bestFirst(rows, 'cos').map(({ label }) => label)).toEqual(['Costs', 'My costs', 'product/cost'])
    expect(bestFirst(rows, 'co').map(({ label }) => label)).toEqual(['Costs', 'My costs', 'product/cost', 'Discount'])
  })
})

const put = (text: string, name: string, typed = '/x') => {
  const edited = edit(text)
  edited.type(typed)
  const before = edited.save()
  putBlock(edited.editor, blockChoices.find((kind) => kind.name === name)!, matchAt(edited.editor.state, '/')!)
  return { ...edited, before }
}

const grid = '|  |  |  |\n| --- | --- | --- |\n|  |  |  |\n|  |  |  |'

describe('a block from the menu', () => {
  const blocks = [
    ['Text', 'w', 'w'],
    ['Heading 1', '# w', '# w'],
    ['Heading 2', '## w', '## w'],
    ['Heading 3', '### w', '### w'],
    ['Bulleted list', '- w', '- w'],
    ['Numbered list', '1. w', '1. w'],
    ['To-do list', '- [ ] w', '- [ ] w'],
    ['Quote', '> w', '> w'],
    ['Code block', '```\nw\n```', 'Words\n\n```\nw\n```'],
    ['Table', grid.replace('|  |', '| w |'), `Words\n\n${grid.replace('|  |', '| w |')}`],
    ['Divider', '---\n\nw', 'Words\n\n---\n\nw'],
  ] as const
  const [above, below] = ['* _a_\n*  b\n\nSetext\n======\n\n', '\n\n|x|y|\n|-|-:|\n|1|2|\n\nEnd __here__.\n']

  it.each(blocks)('%s takes the place of an empty line, and opens again as it was', (name, saved) => {
    const edited = edit('First')
    edited.editor.commands.setTextSelection(edited.editor.state.doc.content.size - 1)
    edited.editor.commands.splitBlock()
    edited.type('/x')
    putBlock(edited.editor, blockChoices.find((kind) => kind.name === name)!, matchAt(edited.editor.state, '/')!)
    // The caret is where the next words belong.
    edited.type('w')
    const text = edited.save()
    expect(text).toBe(`First\n\n${saved}`)
    expect(openMarkdown(text).content.content!.map(({ type }) => type)).toEqual(
      edited.editor.getJSON().content!.filter((node, i, all) => i < all.length - 1 || node.content).map(({ type }) => type),
    )
  })

  it.each(blocks)('%s keeps the words of its line and all other blocks', (name, turned, added) => {
    const { save, type } = put(`${above}Words^${below}`, name, ' /x')
    if (added !== turned) type('w')
    // Beside a block that is new, the gap is one empty line.
    const oneGap = (text: string) => text.replace(/\n{3,}/g, '\n\n')
    expect(oneGap(save())).toBe(oneGap(above + (added === turned ? turned.replace('w', 'Words') : added) + below))
  })

  it.each(['Table', 'Divider', 'Code block'])('%s leaves a list whose item is empty, which could not hold it', (name) => {
    const edited = edit('- one^')
    edited.editor.commands.splitListItem('listItem')
    edited.type('/x')
    putBlock(edited.editor, blockChoices.find((kind) => kind.name === name)!, matchAt(edited.editor.state, '/')!)
    const kinds = openMarkdown(edited.save()).content.content!.map(({ type }) => type)
    expect(kinds).toEqual(['bulletList', { Table: 'table', Divider: 'horizontalRule', 'Code block': 'codeBlock' }[name]])
  })

  it.each([
    ['Text', 'one\n\n- in\n- it\n\n* two'],
    ['Heading 1', '# one\n\n- in\n- it\n\n* two'],
    ['Quote', '> one\n\n- in\n- it\n\n* two'],
  ])('%s takes an item with a list in it out of its list', (name, saved) => {
    const { save, editor, before } = put('- one^\n  - in\n  - it\n- two', name, ' /x')
    expect(save()).toBe(saved)
    undo(editor.state, editor.view.dispatch)
    expect(save()).toBe(before)
  })

  it.each([
    ['- a\n  - one^\n    - in\n  - b\n- c', 'Heading 1', '- a\n\n  # one\n  - in\n  - b\n- c'],
    ['- [ ] one^\n  - [ ] in\n- [ ] b', 'Heading 1', '# one\n\n- [ ] in\n\n* [ ] b'],
    ['> one^', 'Heading 1', '> # one'],
    ['- a\n\n  one^', 'Heading 1', '- a\n\n  # one'],
  ])('a heading where %j is', (text, name, saved) => expect(put(text, name, ' /x').save()).toBe(saved))

  it.each(['Bulleted list', 'Heading 2', 'Quote'])('%s changes nothing where it is that kind already', (name) => {
    const text = { 'Bulleted list': '- one ^', 'Heading 2': '## one ^', Quote: '> one ^' }[name]!
    expect(put(text, name, ' /x').save().trimEnd()).toBe(text.replace(' ^', ''))
  })

  it.each(blockChoices.map(({ name }) => name))('%s goes with one Undo, which brings the typed words back', (name) => {
    const { editor, before, save } = put('Words ^', name, ' /x')
    undo(editor.state, editor.view.dispatch)
    expect(save()).toBe(before)
  })
})

it('A note link takes the place of the typed words, bold stays bold, and one Undo brings them back', () => {
  const { editor, type, save } = edit('* a\n\nSee **the^ rest**.\n')
  type(' [[co')
  putNoteLink(editor, 'product/Costs', matchAt(editor.state, '[[')!)
  expect(save()).toBe('* a\n\nSee **the [[product/Costs]] rest**.\n')
  undo(editor.state, editor.view.dispatch)
  expect(editor.state.doc.lastChild!.textContent).toBe('See the [[co rest.')
})
