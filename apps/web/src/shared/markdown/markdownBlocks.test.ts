import { Editor, Extension } from '@tiptap/core'
import { closeHistory } from '@tiptap/pm/history'
import { DOMParser, type Node as EditorNode } from '@tiptap/pm/model'
import { CellSelection } from '@tiptap/pm/tables'
import { describe, expect, it } from 'vitest'
import { setLanguage } from './codeBlock'
import { openMarkdown, saveMarkdown } from './markdownDocument'
import { markdownExtensions } from './markdownExtensions'
import { addColumn, addRow, alignColumn } from './tables'

// Without a screen there is nothing to put the focus in.
const noFocus = Extension.create({ name: 'noFocus', priority: 1, addCommands: () => ({ focus: () => () => true }) })

/** The whole editor, with its keys and plugins, without a screen. */
function edit(text: string) {
  const file = openMarkdown(text)
  const editor = new Editor({ element: null, content: file.content, extensions: [...markdownExtensions, noFocus] })
  editor.view.updateState(editor.state.reconfigure({ plugins: editor.extensionManager.plugins }))
  const originals = editor.state.doc
  const find = (words: string) => {
    let at = -1
    editor.state.doc.descendants((node, pos) => {
      if (at < 0 && node.isText && node.text!.includes(words)) at = pos + node.text!.indexOf(words) + words.length
    })
    expect(at, `"${words}" is in the editor`).toBeGreaterThan(-1)
    return at
  }
  return {
    editor,
    find,
    /** Puts the caret behind some words, or selects from there to behind others. */
    at: (from: string, to = from) => editor.commands.setTextSelection({ from: find(from), to: find(to) }),
    type: (words: string) => editor.view.dispatch(editor.state.tr.insertText(words)),
    press(keys: string) {
      const key = keys.split('-').at(-1)!
      const mod = keys.startsWith('Mod')
      const mac = /Mac/.test(navigator.platform)
      const event = { key, keyCode: 0, shiftKey: keys.startsWith('Shift'), metaKey: mod && mac, ctrlKey: mod && !mac, altKey: false }
      editor.state.plugins.some((plugin) => plugin.props.handleKeyDown?.call(plugin, editor.view, event as KeyboardEvent))
    },
    save: () => saveMarkdown(editor.state.doc, file, originals),
  }
}

type Edited = ReturnType<typeof edit>

/** What `change` does to the text between two others that keep their own style. */
function changed(text: string, change: (edited: Edited) => void) {
  const [above, below] = ['* _a_\n*  b\n\nSetext\n======\n\n\n', '\n\n\n|x|y|\n|-|-:|\n|1|2|\n\nEnd __here__.\n']
  const edited = edit(above + text + below)
  expect(edited.save()).toBe(above + text + below)
  change(edited)
  const saved = edited.save()
  expect(saved.startsWith(above), saved).toBe(true)
  expect(saved.endsWith(below), saved).toBe(true)
  return saved.slice(above.length, saved.length - below.length)
}

describe('a table', () => {
  const table = '|Name|Sum|\n|:-|-:|\n|Ink|12|\n|Pen|7|'

  it.each<[string, (edited: Edited) => void, string]>([
    ['a row more', (e) => (e.at('Ink'), addRow(e.editor)), '| Name | Sum |\n| :-- | --: |\n| Ink | 12 |\n|  |  |\n| Pen | 7 |'],
    ['a row more by Tab', (e) => (e.at('7'), e.press('Tab')), '| Name | Sum |\n| :-- | --: |\n| Ink | 12 |\n| Pen | 7 |\n|  |  |'],
    ['a column more', (e) => (e.at('Ink'), addColumn(e.editor)), '| Name |  | Sum |\n| :-- | --- | --: |\n| Ink |  | 12 |\n| Pen |  | 7 |'],
    ['a row less', (e) => (e.at('Ink'), e.editor.commands.deleteRow()), '| Name | Sum |\n| :-- | --: |\n| Pen | 7 |'],
    ['a column less', (e) => (e.at('Ink'), e.editor.commands.deleteColumn()), '| Sum |\n| --: |\n| 12 |\n| 7 |'],
    ['a column in the centre', (e) => (e.at('Ink'), alignColumn(e.editor, 'center')), '| Name | Sum |\n| :-: | --: |\n| Ink | 12 |\n| Pen | 7 |'],
  ])('gets %s', (_, change, saved) => {
    // Rows that nobody touched may keep how they were written.
    const plain = (text: string) => text.replace(/ *\| */g, '|').replace(/:-+/g, ':-').replace(/-+:/g, '-:')
    expect(plain(changed(table, change))).toBe(plain(saved))
  })

  it('goes down by Enter, and then on below it', () => {
    const edited = edit(`${table}\n\nEnd.\n`)
    edited.at('Ink')
    edited.press('Enter')
    edited.type('cil')
    edited.press('Enter')
    edited.type('Below')
    expect(edited.save()).toContain('Pencil')
    expect(edited.save()).toMatch(/7 ?\|\n\nBelow\n\nEnd\.\n$/)
  })

  it('stays when all its cells are cleared', () => {
    const { editor, press, save } = edit(`${table}\n`)
    const cells: number[] = []
    editor.state.doc.descendants((node, pos) => void (/^table(?:Cell|Header)$/.test(node.type.name) && cells.push(pos)))
    editor.view.dispatch(editor.state.tr.setSelection(CellSelection.create(editor.state.doc, cells[0], cells.at(-1)!)))
    press('Backspace')
    expect(editor.state.doc.firstChild!.type.name).toBe('table')
    expect(save().replace(/[ :-]/g, '')).toBe('|||\n|||\n|||\n|||\n')
  })

  it('keeps a typed bar in its cell', () => {
    expect(changed(table, (e) => (e.at('Ink'), e.type('|x')))).toContain('Ink\\|x')
  })
})

describe('a to-do list', () => {
  const list = '* [ ] One\n* [X] Two\n    * [ ] In\n* [ ] Three'

  it('checks only the item with the caret', () => {
    const toggle = (words: string) => changed(list, (e) => (e.at(words), e.press('Mod-Enter')))
    expect(toggle('One')).toBe(list.replace('[ ] One', '[x] One'))
    expect(toggle('Two')).toBe(list.replace('[X] Two', '[ ] Two'))
    expect(toggle('In')).toBe(list.replace('[ ] In', '[x] In'))
  })

  it('goes on with an item that is not checked', () => {
    const edited = edit('- [x] Two\n')
    edited.at('Two')
    edited.press('Enter')
    edited.type('New')
    expect(edited.save()).toBe('- [x] Two\n- [ ] New\n')
  })
})

describe('a block of code', () => {
  const code = '~~~ts title="x.ts" {1}\ngo(a) {\n  b()\n}\n~~~'
  it('changes only the word for its language', () => {
    const choose = (text: string, name: string) => changed(text, ({ editor, find }) => setLanguage(editor, editor.state.doc.resolve(find('go')).before(1), name))
    const plain = (text: string) => text.replaceAll('~~~', '```')
    expect(plain(choose(code, 'python'))).toBe(plain(code.replace('ts title', 'python title')))
    expect(plain(choose(code, ''))).toBe(plain(code.replace('ts title', 'text title')))
    expect(choose('```ts\ngo\n```', '')).toBe('```\ngo\n```')
    expect(choose('```\ngo\n```', 'go')).toBe('```go\ngo\n```')
  })

  it('moves its lines two spaces in and out', () => {
    const edited = edit('```\none\ntwo\nthree\n```\n')
    edited.at('one', 'tw')
    edited.press('Tab')
    expect(edited.save()).toBe('```\n  one\n  two\nthree\n```\n')
    edited.press('Shift-Tab')
    expect(edited.save()).toBe('```\none\ntwo\nthree\n```\n')
    edited.at('one')
    edited.press('Tab')
    expect(edited.save()).toBe('```\none  \ntwo\nthree\n```\n')
  })

  it('is not what a pasted source block becomes, which is a `pre` too', () => {
    const rules = DOMParser.fromSchema(edit('a').editor.schema).rules.filter((rule) => rule.tag?.startsWith('pre'))
    expect(rules.map((rule) => rule.node)).toEqual(['sourceBlock', 'codeBlock'])
  })

  it.each(['-', '1.', '- [ ]'])('moves its lines also below and inside a list that starts with "%s"', (sign) => {
    const inside = ' '.repeat(sign === '1.' ? 3 : 2)
    const texts = [
      `${sign} a\n*  b\n\n~~~js\nlet x\ny\n~~~\n`,
      `${sign} a\n${sign} b\n\n${inside}~~~js\n${inside}let x\n${inside}y\n${inside}~~~\n`,
      `${sign} b\n\n${inside}~~~js\n${inside}let x\n${inside}y\n${inside}~~~\n`,
    ]
    for (const text of texts) {
      const edited = edit(text)
      edited.at('let', 'y')
      const before = edited.editor.state.doc.toString()
      edited.press('Tab')
      expect(edited.editor.state.doc.toString()).toBe(before.replace('let x\\ny', '  let x\\n  y'))
      edited.press('Shift-Tab')
      expect(edited.save()).toBe(text)
      edited.press('Shift-Tab')
      expect(edited.save()).toBe(text)
      edited.editor.commands.setTextSelection(edited.find('let') - 3)
      edited.press('Tab')
      expect(edited.editor.state.doc.toString()).toBe(before.replace('let x', '  let x'))
    }
  })
})

describe('blocks side by side', () => {
  const kinds: Record<string, string> = {
    text: 'Some _soft_ words\non two lines.',
    heading: 'Head\n----',
    list: '* a\n*  b',
    tasks: '- [ ] a\n- [X] b\n    - [ ] c',
    table: '|a|b|\n|-|:-:|\n|1|`x\\|y`|',
    code: '~~~js one two\nlet a\n\n\nlet b\n~~~',
    quote: '> a\n> - b',
    html: '<div>\nkeep\n</div>',
    rule: '***',
  }
  const names = Object.keys(kinds)
  /** All but the signs of lists, which tell two lists apart, and the empty line at the end. */
  const shown = (doc: EditorNode) =>
    JSON.stringify(doc.toJSON(), (key, value) => (/^(?:block|label|marker)$/.test(key) ? undefined : value)).replace(
      /,{"type":"paragraph","attrs":{}}]}$/,
      ']}',
    )

  it.each(names)('keep their text when one between them is edited or goes: %s', (middle) => {
    for (const above of names)
      for (const below of names) {
        const [first, last] = [`${kinds[above]}\n\n`, `\n\n\n${kinds[below]}\n`]
        const edited = edit(first + kinds[middle] + last)
        const { editor, save } = edited
        const { doc } = editor.state
        const name = `${above}, ${middle}, ${below}`
        // Two lists of a kind can be one list.
        if (openMarkdown(first + kinds[middle] + last).blocks.length !== 3) continue

        let end = 0
        doc.child(1).descendants((node, pos) => void (node.isText && (end = doc.child(0).nodeSize + 1 + pos + node.nodeSize)))
        if (end) {
          editor.view.dispatch(closeHistory(editor.state.tr.insertText('X', end)))
          const saved = save()
          expect(saved.startsWith(first), `${name}\n${saved}`).toBe(true)
          expect(saved.endsWith(last), `${name}\n${saved}`).toBe(true)
          expect(shown(edit(saved).editor.state.doc), name).toBe(shown(editor.state.doc))
          editor.commands.undo()
          expect(save(), name).toBe(first + kinds[middle] + last)
        }

        editor.view.dispatch(closeHistory(editor.state.tr.delete(doc.child(0).nodeSize, doc.child(0).nodeSize + doc.child(1).nodeSize)))
        expect(shown(edit(save()).editor.state.doc), `${name}\n${save()}`).toBe(shown(editor.state.doc))
      }
    // 81 documents, each opened up to three times: more than the usual 5 s on a busy machine.
  }, 30_000)
})
