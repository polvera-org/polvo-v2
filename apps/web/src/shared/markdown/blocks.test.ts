import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { Editor, Extension, type JSONContent } from '@tiptap/core'
import { redo, undo } from '@tiptap/pm/history'
import { NodeSelection, type Transaction } from '@tiptap/pm/state'
import { describe, expect, it } from 'vitest'
import { blockChoices, putBlock } from './blockKinds'
import { addBelow, blockAtCaret, deleteBlock, duplicateBlock, moveBlock, nextTo, placeFor } from './blocks'
import { openMarkdown, saveMarkdown } from './markdownDocument'
import { markdownExtensions } from './markdownExtensions'

const noFocus = Extension.create({ name: 'noFocus', priority: 1, addCommands: () => ({ focus: () => () => true }) })

function edit(text: string) {
  const file = openMarkdown(text)
  const editor = new Editor({ element: null, content: file.content, extensions: [...markdownExtensions, noFocus] })
  editor.view.updateState(editor.state.reconfigure({ plugins: editor.extensionManager.plugins }))
  const originals = editor.state.doc
  return {
    editor,
    file,
    /** Where the block with this number starts. */
    at(index: number) {
      let pos = 0
      for (let i = 0; i < index; i++) pos += editor.state.doc.child(i).nodeSize
      return pos
    },
    do: (change: (tr: Transaction) => Transaction) => editor.view.dispatch(change(editor.state.tr)),
    caret: (words: string) => {
      editor.state.doc.descendants((node, pos) => {
        if (node.isText && node.text!.includes(words)) editor.commands.setTextSelection(pos + node.text!.indexOf(words) + words.length)
      })
    },
    press(key: 'ArrowUp' | 'ArrowDown') {
      const event = { key, keyCode: 0, shiftKey: true, altKey: true, metaKey: false, ctrlKey: false } as KeyboardEvent
      return editor.state.plugins.some((plugin) => plugin.props.handleKeyDown?.call(plugin, editor.view, event))
    },
    save: () => saveMarkdown(editor.state.doc, file, originals),
  }
}

/** What the blocks are and hold. An empty line writes nothing, and a list can change its sign beside another one. */
const shape = (nodes: JSONContent[]) => {
  const plain = (key: string, value: unknown) => (['block', 'marker'].includes(key) ? undefined : value)
  return JSON.parse(JSON.stringify(nodes.filter((node) => node.type !== 'paragraph' || node.content), plain))
}

/** The file as it is now has the same blocks as the editor. */
const opensAgain = (edited: ReturnType<typeof edit>) => {
  const text = edited.save()
  const opened = edited.editor.schema.nodeFromJSON(openMarkdown(text).content)
  expect(shape(opened.toJSON().content), text).toEqual(shape(edited.editor.getJSON().content!))
}

const folder = fileURLToPath(new URL('fixtures', import.meta.url))
const fixtures = readdirSync(folder).map((name) => [name, readFileSync(join(folder, name), 'utf8').replace(/\r\n?/g, '\n')])

describe('every block of the fixtures', () => {
  it.each(fixtures)('%s: moved and moved back gives the file, and a move changes no other block', (_, text) => {
    const edited = edit(text)
    const { editor, file, at, do: apply, save } = edited
    const count = editor.state.doc.childCount
    for (let i = 0; i < count; i++)
      for (const step of [-1, 1] as const) {
        const to = nextTo(editor.state.doc, at(i), step)
        if (to === null) continue
        apply((tr) => moveBlock(tr, at(i), to))
        expect(editor.state.doc.child(i + step).attrs.block).toBe(i)
        opensAgain(edited)
        // A list takes in what comes right after it, so there the signs may have to change.
        if (!file.content.content!.some(({ type }) => /List$/.test(type!))) for (const block of file.blocks) expect(save()).toContain(block)
        apply((tr) => moveBlock(tr, at(i + step), nextTo(editor.state.doc, at(i + step), -step as -1 | 1)!))
        expect(save()).toBe(text)
      }
  })

  it.each(fixtures)('%s: a copy that is deleted again gives the file', (_, text) => {
    const edited = edit(text)
    const { editor, file, at, do: apply, save } = edited
    for (let i = 0; i < editor.state.doc.childCount; i++) {
      if (editor.state.doc.child(i).attrs.label === 'Properties') continue
      apply((tr) => duplicateBlock(tr, at(i)))
      expect(editor.state.doc.child(i + 1).eq(editor.state.doc.child(i))).toBe(true)
      // Two blocks of indented code are one.
      if (!/^ {4}/.test(file.blocks[i])) opensAgain(edited)
      apply((tr) => deleteBlock(tr, at(i + 1)))
      expect(save()).toBe(text)
    }
  })
})

const text = '---\na: 1\n---\n\nOne __a__\n\n|x|y|\n|-|-:|\n|1|2|\n\n\nTwo\n'

describe('a block', () => {
  it('goes to any place, in its own text, with one Undo', () => {
    const { editor, at, do: apply, save } = edit(text)
    apply((tr) => moveBlock(tr, at(3), placeFor(editor.state.doc, at(3), 1)!))
    expect(save()).toBe('---\na: 1\n---\n\nTwo\n\nOne __a__\n\n|x|y|\n|-|-:|\n|1|2|\n')
    undo(editor.state, editor.view.dispatch)
    expect(save()).toBe(text)
  })

  it('has no place above the properties, and none where it is', () => {
    const { editor, at } = edit(text)
    const { doc } = editor.state
    expect(placeFor(doc, at(2), 0)).toBe(at(1))
    expect(placeFor(doc, at(2), 2)).toBe(null)
    expect(placeFor(doc, at(2), 3)).toBe(null)
    expect(placeFor(doc, at(1), 0)).toBe(null)
    expect(nextTo(doc, at(1), -1)).toBe(null)
    expect(nextTo(doc, at(3), 1)).toBe(null)
    for (const to of [1, 2, 3, 4]) expect(placeFor(doc, 0, to)).toBe(null)
  })

  it('does not go below the empty line at the end', () => {
    const { editor, at } = edit('One\n\nTwo\n')
    editor.commands.insertContentAt(editor.state.doc.content.size, { type: 'paragraph' })
    expect(nextTo(editor.state.doc, at(1), 1)).toBe(null)
    expect(placeFor(editor.state.doc, at(0), 3)).toBe(at(2))
  })

  it('is copied in its own text, and only the last one leaves an empty line', () => {
    const { at, do: apply, save } = edit(text)
    apply((tr) => duplicateBlock(tr, at(2)))
    expect(save()).toBe(text.replace('|1|2|\n', '|1|2|\n\n|x|y|\n|-|-:|\n|1|2|\n'))
    const one = edit('One\n')
    one.do((tr) => deleteBlock(tr, 0))
    expect(one.editor.getJSON().content).toHaveLength(1)
    expect(one.save()).toBe('')
  })

  it('gets an empty line below, which writes nothing, or is that line', () => {
    const { editor, at, do: apply, save } = edit(text)
    apply((tr) => addBelow(tr, at(1)))
    expect(editor.state.doc.childCount).toBe(5)
    expect(editor.state.selection.from).toBe(at(2) + 1)
    expect(save()).toBe(text)
    apply((tr) => addBelow(tr, at(2)))
    expect(editor.state.doc.childCount).toBe(5)
    expect(editor.state.selection.from).toBe(at(2) + 1)
  })

  it('moves with Alt, Shift and an arrow, and the caret stays in its words', () => {
    const { editor, caret, press, save } = edit(text)
    caret('Tw')
    expect(press('ArrowUp')).toBe(true)
    expect(save()).toBe('---\na: 1\n---\n\nOne __a__\n\nTwo\n\n|x|y|\n|-|-:|\n|1|2|\n')
    expect(editor.state.selection.$from.parent.textContent).toBe('Two')
    expect(editor.state.selection.$from.parentOffset).toBe(2)
    for (let i = 0; i < 4; i++) press('ArrowUp')
    expect(save()).toMatch(/^---\na: 1\n---\n\nTwo\n\nOne/)
    for (let i = 0; i < 4; i++) press('ArrowDown')
    expect(save()).toBe(text)
  })

  it('is the one with the caret, also in a cell, or the one that is selected, and never one of several', () => {
    const { editor, at, caret } = edit(text)
    caret('1')
    expect(blockAtCaret(editor.state)).toBe(at(2))
    editor.view.dispatch(editor.state.tr.setSelection(NodeSelection.create(editor.state.doc, at(3))))
    expect(blockAtCaret(editor.state)).toBe(at(3))
    editor.commands.setTextSelection({ from: at(1) + 1, to: at(3) + 2 })
    expect(blockAtCaret(editor.state)).toBe(null)
    editor.commands.selectAll()
    expect(blockAtCaret(editor.state)).toBe(null)
  })

  it('that is selected is not replaced by what is typed after it has moved', () => {
    const { editor, at, do: apply, save } = edit(text)
    editor.view.dispatch(editor.state.tr.setSelection(NodeSelection.create(editor.state.doc, at(3))))
    apply((tr) => moveBlock(tr, at(3), at(1)))
    editor.view.dispatch(editor.state.tr.insertText('x'))
    expect(save()).toContain('\n\nxTwo\n\nOne')
  })
})

describe('lists beside each other', () => {
  it.each([
    'Text\n\n- a\n- b\n\n* [ ] one\n* [ ] two\n\nEnd\n',
    '- a\n\n* c\n\n- b\n',
    '- a\n\n* b\n\n- [ ] c\n\n* d\n\n+ e\n',
    '1. a\n\n1) b\n\n1. c\n\n- d\n\n* e\n',
  ])('stay apart when one is copied, moved or deleted: %j', (text) => {
    const { childCount } = edit(text).editor.state.doc
    for (let i = 0; i < childCount; i++) {
      const copied = edit(text)
      copied.do((tr) => duplicateBlock(tr, copied.at(i)))
      opensAgain(copied)
      const deleted = edit(text)
      deleted.do((tr) => deleteBlock(tr, deleted.at(i)))
      opensAgain(deleted)
      for (let to = 0; to <= childCount; to++) {
        const moved = edit(text)
        const place = placeFor(moved.editor.state.doc, moved.at(i), to)
        if (place === null) continue
        moved.do((tr) => moveBlock(tr, moved.at(i), place))
        opensAgain(moved)
      }
    }
  })

  it('stay apart when the text between them is deleted', () => {
    const edited = edit('- a\n\nText\n\n- b\n\n* c\n')
    edited.editor.commands.deleteRange({ from: edited.at(1), to: edited.at(2) })
    opensAgain(edited)
  })
})

describe('when all below the properties goes, an empty line with the caret takes its place', () => {
  it.each([
    ['by the action', '---\na: 1\n---\n\nOnly\n', ({ editor, at }: ReturnType<typeof edit>) => editor.view.dispatch(deleteBlock(editor.state.tr, at(1)))],
    ['when it is selected', '---\na: 1\n---\n\n---\n', ({ editor, at }: ReturnType<typeof edit>) => {
      editor.commands.setNodeSelection(at(1))
      editor.commands.deleteSelection()
    }],
    ['when its words are selected', '---\na: 1\n---\n\nOne\n\nTwo\n', ({ editor, at }: ReturnType<typeof edit>) => {
      editor.commands.setTextSelection({ from: at(1) + 1, to: at(2) + 4 })
      editor.commands.deleteSelection()
    }],
  ])('%s', (_, text, remove) => {
    const edited = edit(text)
    const { editor, save } = edited
    remove(edited)
    expect(editor.state.doc.childCount).toBe(2)
    editor.view.dispatch(editor.state.tr.insertText('n'))
    expect(save()).toBe('---\na: 1\n---\n\nn\n')
    undo(editor.state, editor.view.dispatch)
    while (undo(editor.state, editor.view.dispatch));
    expect(save()).toBe(text)
  })
})

it('A file with only properties stays as it is, also after an undo', () => {
  const text = '---\na: 1\n---\n'
  const { editor, save } = edit(text)
  expect(save()).toBe(text)
  editor.commands.insertContentAt(editor.state.doc.content.size, { type: 'paragraph', content: [{ type: 'text', text: 'n' }] })
  expect(save()).toBe('---\na: 1\n---\n\nn\n')
  undo(editor.state, editor.view.dispatch)
  expect(save()).toBe(text)
})

it('The mark that a file can start with stays there, and no letter is lost', () => {
  const { at, do: apply, save } = edit('\uFEFF# One\n\nTwo.\n\nThree.\n')
  apply((tr) => moveBlock(tr, at(2), 0))
  expect(save()).toBe('\uFEFFThree.\n\n# One\n\nTwo.\n')
})

it('Nothing gets above the properties', () => {
  const { editor, save } = edit(text)
  const { doc } = editor.state
  editor.view.dispatch(editor.state.tr.insert(0, doc.child(3)))
  expect(editor.state.doc.eq(doc)).toBe(true)
  editor.view.dispatch(editor.state.tr.delete(0, doc.child(0).nodeSize))
  expect(save()).toMatch(/^\s*One/)
})

/** Puts the caret after `words` and takes the block from the menu of "/". */
function choose({ editor, caret }: ReturnType<typeof edit>, words: string, name: string) {
  caret(words)
  editor.view.dispatch(editor.state.tr.insertText(' /x'))
  const to = editor.state.selection.from
  putBlock(editor, blockChoices.find((kind) => kind.name === name)!, { from: to - 3, to })
}

describe('a block put into a list', () => {
  it.each(['    ', '\t'])('indented by %j opens again as the same list', (indent) => {
    const edited = edit(`- one\n- two\n${indent}- deep\n`)
    choose(edited, 'two', 'Code block')
    opensAgain(edited)
  })

  it.each(['  ', '    '])('as a divider into a nested item leaves it nested (%j)', (indent) => {
    const edited = edit(`- one\n- two\n${indent}- deep\n`)
    choose(edited, 'deep', 'Divider')
    expect(edited.save()).toBe('- one\n- two\n  - deep\n\n    ---\n')
    expect(String(edit(edited.save()).editor.state.doc)).toBe(
      'doc(bulletList(listItem(paragraph("one")), listItem(paragraph("two"), bulletList(listItem(paragraph("deep"), horizontalRule)))))',
    )
  })
})

/** Types `added` after `words`. */
function type({ editor, caret }: ReturnType<typeof edit>, words: string, added: string) {
  caret(words)
  editor.view.dispatch(editor.state.tr.insertText(added))
}

describe('a bare address', () => {
  it.each([
    ['https://a.b/c_d\n', 'c_', 'https://a.b/c_newd\n'],
    ['see www.a.b/cd now\n', '/c', 'see www.a.b/cnewd now\n'],
    ['me@a.bcd\n', 'me', 'menew@a.bcd\n'],
    ['https://a.b/c_d\n', 'c_d', 'https://a.b/c_dnew\n'],
    ['[https://a.b/c_d](https://a.b/c_d)\n', 'c_', 'https://a.b/c_newd\n'],
    ['[https://a.b/c_d](https://else.where)\n', 'c_', '[https://a.b/c_newd](https://else.where)\n'],
    ['[the page](https://a.b)\n', 'the', '[thenew page](https://a.b)\n'],
  ])('leads where its words say after they change: %j', (text, words, saved) => {
    const edited = edit(text)
    type(edited, words, 'new')
    expect(edited.save()).toBe(saved)
    undo(edited.editor.state, edited.editor.view.dispatch)
    expect(edited.save()).toBe(text)
  })

  it('does not take in a full stop typed after it, and follows on behind it', () => {
    const edited = edit('https://a.b/page\n')
    type(edited, 'page', '.')
    expect(edited.save()).toBe('[https://a.b/page.](https://a.b/page)\n')
    type(edited, 'page.', 'html')
    expect(edited.save()).toBe('https://a.b/page.html\n')
  })

  it('follows while its end is deleted and typed again', () => {
    const edited = edit('https://a.b/c\n')
    for (let end = 14; end > 9; end--) edited.editor.view.dispatch(edited.editor.state.tr.delete(end - 1, end))
    type(edited, 'https://', 'd.e')
    expect(edited.save()).toBe('https://d.e\n')
  })

  it.each(['https://a.b/cd\n', 'see www.a.b/cd now\n', 'me@a.bcd\n'])('is one link again after Enter inside it and Backspace: %j', (text) => {
    const from = text.indexOf(text.match(/https|www|me@/)![0]) + 1
    const address = text.trim().split(' ').find((word) => word.includes('.'))!
    for (let cut = from + 1; cut < from + address.length; cut++) {
      const edited = edit(text)
      edited.editor.commands.setTextSelection(cut)
      edited.editor.commands.splitBlock()
      edited.editor.commands.joinBackward()
      expect(edited.save(), `cut at ${cut}`).toBe(text)
    }
  })

  it('keeps its link when other words take its place', () => {
    const edited = edit('https://a.b\n')
    edited.editor.commands.setTextSelection({ from: 1, to: 12 })
    edited.editor.view.dispatch(edited.editor.state.tr.insertText('there'))
    expect(edited.save()).toBe('[there](https://a.b)\n')
  })
})

describe('a list that is shown as source', () => {
  it.each([
    ['- # h\n- b\n', '* # h\n* b'],
    ['1. # h\n2. b\n', '1) # h\n2) b'],
    ['- <b>h</b>\n- b\n', '* <b>h</b>\n* b'],
  ])('stays apart from its copy: %j', (text, copy) => {
    const edited = edit(text)
    edited.do((tr) => duplicateBlock(tr, 0))
    expect(edited.save()).toBe(`${text}\n${copy}\n`)
    expect(edit(edited.save()).editor.state.doc.childCount).toBe(2)
  })
})

describe('a list item that starts with a code block', () => {
  it.each(['- ```\n  code\n  ```\n', '1. ```js\n   code\n   ```\n2. b\n'])('has no empty first line after a change: %j', (text) => {
    const edited = edit(text)
    type(edited, 'code', 'X')
    expect(edited.save()).toBe(text.replace('code', 'codeX'))
    opensAgain(edited)
  })

  it.each(['- [ ] aa\n  ```js\n  x()\n  ```\n', '* [x] aa\n  ~~~\n  x()\n  ~~~\n'])('keeps its code in a to-do item without words: %j', (text) => {
    const edited = edit(text)
    edited.caret('aa')
    const to = edited.editor.state.selection.from
    edited.editor.view.dispatch(edited.editor.state.tr.delete(to - 2, to))
    opensAgain(edited)
    const again = edit(edited.save())
    expect(String(again.editor.state.doc)).toBe('doc(taskList(taskItem(paragraph, codeBlock("x()"))))')
  })
})

it('A list that no writing can open as blocks again keeps the style of its file', () => {
  const edited = edit('- aa\n  - bb\n- cc\n\n  ```\n  x\n  ```\n- dd\n')
  edited.caret('aa')
  const to = edited.editor.state.selection.from
  edited.editor.view.dispatch(edited.editor.state.tr.delete(to - 2, to))
  expect(edited.save()).toBe('- \n  - bb\n- cc\n\n  ```\n  x\n  ```\n- dd\n')
})

describe('a code fence that was never closed', () => {
  it.each([
    ['top\n\n```\ncode\n', '```\ncode\n```\n\ntop'],
    ['top\n\n```\ncode', '```\ncode\n```\n\ntop'],
    ['top\n\n~~~~js\ncode\n\n', '~~~~js\ncode\n\n~~~~\n\ntop'],
  ])('is closed when text comes to stand below it: %j', (text, saved) => {
    const edited = edit(text)
    edited.do((tr) => moveBlock(tr, edited.at(1), 0))
    expect(edited.save()).toBe(saved)
    expect(edit(edited.save()).editor.state.doc.childCount).toBe(2)
    undo(edited.editor.state, edited.editor.view.dispatch)
    expect(edited.save()).toBe(text)
  })
})

describe('an item taken out of a numbered list', () => {
  const text = '1. a\n2. b\n   - n\n3. c\n4. d\n'
  it.each<[string, (edited: ReturnType<typeof edit>) => void]>([
    ['by the keys', ({ editor }) => void editor.commands.liftListItem('listItem')],
    ['as plain text', ({ editor }) => void blockChoices.find(({ name }) => name === 'Text')!.turn(editor.chain()).run()],
    ['by the list button', ({ editor }) => void editor.commands.toggleOrderedList()],
  ])('%s, leaves those below it counting on', (_, take) => {
    const edited = edit(text)
    edited.caret('b')
    take(edited)
    expect(edited.save()).toBe('1. a\n\nb\n\n- n\n\n2. c\n3. d\n')
    opensAgain(edited)
    undo(edited.editor.state, edited.editor.view.dispatch)
    expect(edited.save()).toBe(text)
  })

  it('counts on from the number that the list starts with', () => {
    const edited = edit('5. a\n6. b\n7. c\n')
    edited.caret('b')
    edited.editor.commands.liftListItem('listItem')
    expect(edited.save()).toBe('5. a\n\nb\n\n6. c\n')
  })
})

it('A copy of a numbered list does not change how the list counts', () => {
  const edited = edit('1. a\n2. b\n3. c\n')
  edited.do((tr) => duplicateBlock(tr, 0))
  edited.caret('b')
  edited.editor.commands.liftListItem('listItem')
  // The caret is in the copy, which has another sign than the list above it.
  expect(edited.save()).toBe('1. a\n2. b\n3. c\n\n1) a\n\nb\n\n2. c\n')
  opensAgain(edited)
})

describe('undo and redo give back what was there', () => {
  it.each<[string, string, (edited: ReturnType<typeof edit>) => void]>([
    ['two lists joined by the list button', '1. aa\n2. bb\n\ntext\n\n5. ee\n6. ff\n', (edited) => {
      edited.caret('text')
      edited.editor.commands.toggleOrderedList()
    }],
    ['two lists with other signs joined by Backspace', '5. aa\n6. bb\n\n5) ee\n6) ff\n', (edited) => {
      edited.editor.commands.setTextSelection(edited.editor.state.doc.child(0).nodeSize + 3)
      edited.editor.commands.joinBackward()
    }],
    ['an address typed before its line became a heading', '', ({ editor }) => {
      editor.view.dispatch(editor.state.tr.insertText('open.com'))
      editor.commands.setHeading({ level: 3 })
    }],
    ['a link that leads elsewhere on purpose', '[https://a.b/x](https://a.b/xy)\n', (edited) => type(edited, '/x', 'y')],
  ])('%s', (_, text, change) => {
    const edited = edit(text)
    change(edited)
    const changed = edited.save()
    expect(changed).not.toBe(text)
    undo(edited.editor.state, edited.editor.view.dispatch)
    expect(edited.save()).toBe(text)
    redo(edited.editor.state, edited.editor.view.dispatch)
    expect(edited.save()).toBe(changed)
  })
})

// With everything selected, Tiptap clears the blocks of a document that a change left without text.
describe('with everything selected, in a document without text', () => {
  const selectAll = ({ editor }: ReturnType<typeof edit>) =>
    editor.commands.setTextSelection({ from: 0, to: editor.state.doc.content.size })

  it('Undo goes on back to the deleted text', () => {
    const edited = edit('keep me\n')
    const { editor, do: apply, save } = edited
    apply((tr) => deleteBlock(tr, 0))
    editor.commands.toggleTaskList()
    apply((tr) => duplicateBlock(tr, 0))
    selectAll(edited)
    undo(editor.state, editor.view.dispatch)
    while (undo(editor.state, editor.view.dispatch));
    expect(save()).toBe('keep me\n')
  })

  it('Redo gives the document back as it was, and Undo still works', () => {
    const edited = edit('keep me\n')
    const { editor, do: apply, save } = edited
    apply((tr) => deleteBlock(tr, 0))
    editor.commands.toggleTaskList()
    apply((tr) => duplicateBlock(tr, 0))
    const made = editor.getJSON()
    undo(editor.state, editor.view.dispatch)
    selectAll(edited)
    redo(editor.state, editor.view.dispatch)
    expect(editor.getJSON()).toEqual(made)
    while (undo(editor.state, editor.view.dispatch));
    expect(save()).toBe('keep me\n')
  })
})

describe('an item put under the one above it', () => {
  it.each([
    ['1. aa\n2. bb\n3. cc\n4. dd\n', '1. aa\n2. bb\n   1. cc\n3. dd\n'],
    ['5. aa\n6. bb\n7. cc\n', '5. aa\n6. bb\n   1. cc\n'],
  ])('starts a numbered list at 1: %j', (text, saved) => {
    const edited = edit(text)
    edited.caret('cc')
    edited.editor.commands.sinkListItem('listItem')
    expect(edited.save()).toBe(saved)
  })
})

it.each([
  '- [ ] aa\n  ```js\n  x()\n  ```\n- [x] bb\n  - [ ] cc\n',
  '5) aa\n6) bb\n\t1) cc\n\t2) dd\n7) ee\n\n1. ff\n2. https://a.b/c\n',
  '- # h\n- bb\n\n```\ncode\n',
])('undo gives the file back after a change at any line: %j', (text) => {
  const changes: ((edited: ReturnType<typeof edit>) => unknown)[] = [
    ({ editor }) => editor.commands.liftListItem(editor.isActive('taskItem') ? 'taskItem' : 'listItem'),
    ({ editor }) => editor.commands.sinkListItem(editor.isActive('taskItem') ? 'taskItem' : 'listItem'),
    ({ editor }) => editor.commands.joinBackward(),
    ({ editor }) => editor.commands.toggleOrderedList(),
    ({ editor }) => editor.view.dispatch(editor.state.tr.insertText('y')),
    ({ editor }) => putBlock(editor, blockChoices.find(({ name }) => name === 'Code block')!, editor.state.selection),
    (edited) => edited.do((tr) => duplicateBlock(tr, 0)),
    (edited) => edited.do((tr) => moveBlock(tr, edited.at(edited.editor.state.doc.childCount - 1), 0)),
  ]
  const ends: number[] = []
  edit(text).editor.state.doc.descendants((node, pos) => void (node.isTextblock && ends.push(pos + node.nodeSize - 1)))
  for (const end of ends)
    changes.forEach((change, i) => {
      const edited = edit(text)
      edited.editor.commands.setTextSelection(end)
      change(edited)
      undo(edited.editor.state, edited.editor.view.dispatch)
      expect(edited.save(), `change ${i} at ${end}`).toBe(text)
    })
})
