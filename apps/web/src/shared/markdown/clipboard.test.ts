import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { Editor } from '@tiptap/core'
import { Slice } from '@tiptap/pm/model'
import { undo } from '@tiptap/pm/history'
import { AllSelection } from '@tiptap/pm/state'
import { describe, expect, it } from 'vitest'
import { copiedText, paste, withoutProperties } from './clipboard'
import { openMarkdown, saveMarkdown } from './markdownDocument'
import { markdownExtensions } from './markdownExtensions'
import { sameTree } from './markdownText'
import { treeOf } from './markdownTree'

const folder = fileURLToPath(new URL('./fixtures/', import.meta.url))
const fixtures = readdirSync(folder).map((name) => [name, readFileSync(folder + name, 'utf8').replace(/\r\n?/g, '\n')] as const)
const full = fixtures.filter(([, text]) => text.trim())

/** The editor without a screen, with a file open. */
function edit(text: string) {
  const file = openMarkdown(text)
  const editor = new Editor({ element: null, content: file.content, extensions: markdownExtensions })
  editor.view.updateState(editor.state.reconfigure({ plugins: editor.extensionManager.plugins }))
  const originals = editor.state.doc
  return {
    editor,
    select: (from: number, to = from) => editor.commands.setTextSelection({ from, to }),
    /** The place behind some words. */
    after(words: string) {
      let at = -1
      editor.state.doc.descendants((node, pos) => {
        if (at < 0 && node.isText && node.text!.includes(words)) at = pos + node.text!.indexOf(words) + words.length
      })
      expect(at, words).toBeGreaterThan(-1)
      return at
    },
    paste(text: string, types: Record<string, string> = {}, plain = false) {
      const data = { 'text/plain': text, ...types } as Record<string, string>
      const clipboardData = { getData: (type: string) => data[type] ?? '', files: [] }
      return paste(editor.view, { clipboardData } as unknown as ClipboardEvent, Slice.empty, { plain, refuse: () => {} })
    },
    save: () => saveMarkdown(editor.state.doc, file, originals),
  }
}

/** Pastes behind `here` and gives what is saved. */
function pasted(into: string, text: string, plain = false) {
  const edited = edit(into)
  edited.select(edited.after('here'))
  expect(edited.paste(text, {}, plain)).toBe(true)
  return edited.save()
}

const signs = [
  '# Title',
  '1. First',
  '> quoted',
  '- [ ] a\n- [x] b',
  '```js\nlet a\nlet b\n```',
  '<div>Raw</div>',
  '| a | b |\n| --- | --- |\n| 1 | 2 |',
  '---\na: 1\n---',
]

describe('Markdown that is pasted', () => {
  it.each(signs)('keeps its signs at the end of a line: %j', (text) => {
    expect(pasted('Example here', text)).toBe(`Example here\n\n${text}`)
  })

  it.each(signs)('keeps its signs in the middle of a line: %j', (text) => {
    expect(pasted('Example here text', text)).toBe(`Example here\n\n${text}\n\ntext`)
  })

  it.each([
    ['only words', 'words', 'Example herewords text'],
    ['the spaces around words', ' some words ', 'Example here some words  text'],
    ['the line break of a terminal', ' ls -la\n', 'Example here ls -la text'],
    ['signs and links in words', ' **b** [l](https://a.b) https://c.d', 'Example here **b** [l](https://a.b) https://c.d text'],
    ['an address without a scheme', ' example.com', 'Example here example.com text'],
    ['what looks like a tag', ' Vec<u8>', 'Example here Vec\\<u8> text'],
    ['a sign of a list alone', ' -', 'Example here - text'],
    ['a picture', ' ![a](b.png)', 'Example here !\\[a\\](b.png) text'],
    ['a space', ' ', 'Example here  text'],
    ['paragraphs, the first and the last in the line', ' one\n\ntwo', 'Example here one\n\ntwo text'],
    ['a paragraph and a list', ' one\n\n- two', 'Example here one\n\n- two\n\ntext'],
    ['a line break', ' one\ntwo', 'Example here one\ntwo text'],
  ])('puts in %s', (_, text, saved) => {
    expect(pasted('Example here text', text)).toBe(saved)
  })

  it.each([
    ['a heading', '# My here title', ' new', '# My here new title'],
    ['bold words', 'A **here b** c', 'x', 'A **herex b** c'],
    ['a list', '- here\n- z', ' *a*', '- here *a*\n- z'],
    ['code in a line', 'A `here b` c', '**x**', 'A `here**x** b` c'],
    ['a block of code', '```\nhere\n```', '**x**\n# y', '```\nhere**x**\n# y\n```'],
    ['properties', '---\na: here\n---\n\nText', '\nb: # 2', '---\na: here\nb: # 2\n---\n\nText'],
    ['a cell', '| a |\n| --- |\n| here |', ' b', '| a |\n| --- |\n| here b |'],
  ])('goes into %s', (_, into, text, saved) => {
    const edited = edit(into)
    edited.select(edited.after('here'))
    // A cell pastes by itself, from what the editor reads.
    if (/^\|/.test(into)) return expect(edited.paste(text, {}, true) && edited.save()).toBe(saved)
    edited.paste(text)
    expect(edited.save()).toBe(saved)
  })

  it('takes the place of an empty line, and of an empty item', () => {
    const edited = edit('- one\n- two')
    edited.select(edited.after('two') - 3, edited.after('two'))
    edited.paste('- a\n- b')
    expect(edited.save()).toBe('- one\n- a\n- b')
    expect(edited.editor.state.doc.firstChild!.childCount).toBe(3)

    const empty = edit('')
    empty.paste('# Title\n\nText')
    expect(empty.editor.state.doc.childCount).toBe(2)
    empty.editor.view.dispatch(empty.editor.state.tr.insertText('!'))
    expect(empty.save()).toBe('# Title\n\nText!')
  })

  it.each(signs)('leaves no empty line behind: %j', (text) => {
    const { editor, paste, select, after } = edit('one\n\ntwo\n\nthree')
    select(after('two') - 3, after('two'))
    paste(text)
    expect(editor.state.doc.childCount).toBe(3)
    select(after('one'))
    paste(text)
    expect(editor.state.doc.childCount).toBe(4)
  })

  it('is taken back by one undo, without what was typed before', () => {
    const { editor, paste, save, select, after } = edit('Text here')
    select(after('here'))
    editor.view.dispatch(editor.state.tr.insertText(' typed'))
    paste(' **b**\n\n# c')
    undo(editor.state, editor.view.dispatch)
    expect(save()).toBe('Text here typed')
  })

  it.each(full)('means the same in an empty file: %s', (_, text) => {
    const edited = edit('')
    edited.paste(text)
    expect(sameTree(treeOf(edited.save()).children, treeOf(text).children), edited.save()).toBe(true)
  })

  it.each(full)('loses no letters, and leaves the other blocks as they are: %s', (_, text) => {
    const note = fixtures.find(([name]) => name === 'wiki-note.md')![1]
    const letters = (text: string) => (text.toLowerCase().match(/\p{L}/gu) ?? []).sort().join('')
    const around = ['Some here words.', '- one\n- some here words\n- two', '> some here words', '1. [ ] some here words', '# Some here words']
    for (const into of around) {
      const saved = pasted(`${note}\n\n${into}\n\n*  last\n`, text)
      expect(saved.startsWith(note.trimEnd()), into).toBe(true)
      expect(saved.endsWith('last\n'), into).toBe(true)
      const [had, has] = [letters(note + into + text + 'last'), letters(saved)]
      // Not the numbers: those of a list may be counted anew.
      expect(has, saved).toBe(had)
    }
  })
})

describe('Plain text that is pasted as it is', () => {
  it.each([
    [' **a** # b', 'Example here \\*\\*a\\*\\* # b text'],
    ['\n# a\nb', 'Example here\n\n\\# a\n\nb text'],
  ])('has no formatting: %j', (text, saved) => expect(pasted('Example here text', text, true)).toBe(saved))
})

describe('An address over words', () => {
  const over = (text: string) => {
    const edited = edit('See the docs here')
    edited.select(edited.after('See '), edited.after('docs'))
    edited.paste(text)
    return edited.save()
  }
  it.each([
    ['https://a.b/c', 'See [the docs](https://a.b/c) here'],
    ['www.example.com\n', 'See [the docs](https://www.example.com) here'],
    ['mailto:a@b.co', 'See [the docs](mailto:a@b.co) here'],
    ['package.name', 'See package.name here'],
    ['System.in', 'See System.in here'],
    ['v1.2.io', 'See v1.2.io here'],
    ['example.com', 'See example.com here'],
    ['a@b.co', 'See [a@b.co](mailto:a@b.co) here'],
    ['report.pdf', 'See report.pdf here'],
    ['notes.md', 'See notes.md here'],
    ['javascript:alert(1)', 'See javascript:alert(1) here'],
    ['ftp://a.b/c', 'See ftp://a.b/c here'],
    ['two words', 'See two words here'],
  ])('%j', (text, saved) => expect(over(text)).toBe(saved))
})

describe('What is copied', () => {
  const copied = (text: string, from?: string, to = from) => {
    const { editor, select, after } = edit(text)
    if (from) select(after(from), after(to!))
    else editor.view.dispatch(editor.state.tr.setSelection(new AllSelection(editor.state.doc)))
    return copiedText(editor.state.selection.content())
  }

  it('is Markdown when it is more than a part of one block', () => {
    const text = '## Head\n\nA [[Note]] and `code`\n\n* one\n* two\n\n<div>Raw</div>\n\n```js\na\n```'
    expect(copied(text)).toBe(text)
    expect(copied(text, 'He', 'one')).toBe('## ad\n\nA [[Note]] and `code`\n\n* one')
    expect(copied('---\na: 1\n---\n\nText')).toBe('---\na: 1\n---\n\nText')
  })

  it('is left to the editor in one block, which copies its words', () => {
    expect(copied('A Vec\\<u8> b', 'A ', 'u8')).toBe('')
    expect(copied('- one two\n- three', 'one', 'two')).toBe('')
  })
})

describe('Properties of another file', () => {
  it('are pasted as Markdown', () => {
    const { editor } = edit('---\na: 1\n---\n\nText')
    const { size } = editor.state.doc.content
    for (const from of [0, 1]) {
      const slice = withoutProperties(editor.state.doc.slice(from, size - 1))
      expect(slice.content.firstChild!.attrs.label).toBe('Markdown')
      expect(slice.content.firstChild!.textContent).toBe('---\na: 1\n---')
      expect([slice.openStart, slice.openEnd]).toEqual([0, 1])
    }
  })

  it('stay a part of a line when only words of them were copied', () => {
    const { editor, after, select } = edit('---\na: 1\n---\n\nText')
    select(after('a: ') , after('a: 1'))
    const slice = withoutProperties(editor.state.selection.content())
    expect(slice.content.firstChild!.textContent).toBe('1')
    expect(slice.openStart).toBe(1)
  })
})
