import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { JSONContent } from '@tiptap/core'
import { MarkdownManager } from '@tiptap/markdown'
import { history, undo } from '@tiptap/pm/history'
import { joinBackward } from '@tiptap/pm/commands'
import { Fragment, type Node as EditorNode } from '@tiptap/pm/model'
import { EditorState, TextSelection, type Transaction } from '@tiptap/pm/state'
import { describe, expect, it } from 'vitest'
import { asSaved, asShown } from '../lineEndings'
import { openMarkdown, saveMarkdown } from './markdownDocument'
import { schema } from './markdownText'
import { treeOf } from './markdownTree'

const files = (folder: string) =>
  readdirSync(folder, { recursive: true, encoding: 'utf8' })
    .filter((path) => path.endsWith('.md'))
    .map((path) => [path, readFileSync(join(folder, path), 'utf8')] as const)
const fixtures = files(fileURLToPath(new URL('./fixtures', import.meta.url)))
const docs = files(fileURLToPath(new URL('../../../../../docs', import.meta.url)))

/** An editor without a screen. */
function edit(text: string) {
  const file = openMarkdown(asShown(text))
  const originals = schema.nodeFromJSON(file.content)
  let state = EditorState.create({ doc: originals, plugins: [history()] })
  return {
    file,
    get state() {
      return state
    },
    dispatch: (tr: Transaction) => void (state = state.apply(tr)),
    save: () => {
      const next = saveMarkdown(state.doc, file, originals)
      return next === asShown(text) ? text : asSaved(next, text)
    },
  }
}

/** The end of the first text in the block with this number, or `null` when it holds no text. */
function endOfText(doc: EditorNode, block: number): number | null {
  let end: number | null = null
  doc.forEach((node, offset, i) => {
    if (i !== block) return
    if (node.isTextblock) end = offset + node.nodeSize - 1
    node.descendants((child, at) => {
      if (end === null && child.isTextblock) end = offset + 1 + at + child.nodeSize - 1
      return end === null
    })
  })
  return end
}

const withoutNumbers = (node: JSONContent): JSONContent => {
  const { block: _, label: __, ...attrs } = node.attrs ?? {}
  return { ...node, attrs, content: node.content?.map(withoutNumbers) }
}

const shownIn = (doc: EditorNode) => withoutNumbers(doc.toJSON())

/** Opens `text`, puts `added` after the first `after` and gives what is saved. */
function type(text: string, after: string, added = 'X') {
  const editor = edit(text)
  let at = -1
  editor.state.doc.descendants((node, pos) => {
    if (at < 0 && node.isText && node.text!.includes(after)) at = pos + node.text!.indexOf(after) + after.length
  })
  expect(at, `"${after}" is in the editor`).toBeGreaterThan(-1)
  editor.dispatch(editor.state.tr.insertText(added, at))
  return editor.save()
}

const types = (text: string) => openMarkdown(text).content.content!.map((node) => node.type)

describe.each(fixtures)('%s', (_, text) => {
  it('opens and saves as the same bytes', () => {
    const editor = edit(text)
    expect(editor.save()).toBe(text)
    // The empty line that the editor keeps at the end.
    editor.dispatch(editor.state.tr.insert(editor.state.doc.content.size, schema.nodes.paragraph.create()))
    expect(editor.save()).toBe(text)
  })

  it('changes only the block that is edited, and shows the same when opened again', () => {
    const shown = asShown(text)
    const { blocks, gaps } = openMarkdown(shown)
    blocks.forEach((_, i) => {
      const editor = edit(text)
      const at = endOfText(editor.state.doc, i)
      if (at === null) return
      editor.dispatch(editor.state.tr.insertText(' word', at))
      const saved = asShown(editor.save())
      const before = blocks.slice(0, i).map((block, j) => gaps[j] + block).join('') + gaps[i]
      const after = blocks.slice(i + 1).map((block, j) => gaps[i + 1 + j] + block).join('') + gaps.at(-1)
      expect(saved.startsWith(before)).toBe(true)
      expect(saved.endsWith(after)).toBe(true)
      expect(saved.slice(before.length, saved.length - after.length)).toContain('word')
      if (editor.state.doc.child(i).type.name !== 'sourceBlock')
        expect(shownIn(edit(saved).state.doc)).toEqual(shownIn(editor.state.doc))
      undo(editor.state, editor.dispatch)
      expect(editor.save()).toBe(text)
    })
  })
})

it('keeps every file of the docs, and shows nearly all of it as a document', { timeout: 30_000 }, () => {
  let [all, source] = [0, 0]
  for (const [path, text] of docs) {
    expect(edit(text).save(), path).toBe(text)
    for (const kind of types(asShown(text))) {
      all++
      if (kind === 'sourceBlock') source++
    }
  }
  expect(all).toBeGreaterThan(100)
  expect(source / all).toBeLessThan(0.05)
})

it('shows what it cannot edit as its Markdown', () => {
  const source = (text: string) => expect(types(text), text).toContain('sourceBlock')
  for (const text of ['---\na: 1\n---\n', '<!-- a -->', '<p>a</p>', 'a <kbd>b</kbd>', '![a](b.png)', 'a[^1]\n\n[^1]: b'])
    source(text)
  source('[a][b]\n\n[b]: https://example.com')
  for (const text of ['| a |\n| --- |\n| b |', '- [ ] a', '> [!NOTE]\n> a', '[[a]]', '    code'])
    expect(types(text), text).not.toContain('sourceBlock')
})

describe('an edited block', () => {
  it.each([
    ['Use snake_case and R&D here.\n', 'here', 'Use snake_case and R&D hereX.\n'],
    ['See [[Other Note|words]] now.\n', 'now', 'See [[Other Note|words]] nowX.\n'],
    ['````md\n```\na\n```\n````\n', 'a', '````md\n```\naX\n```\n````\n'],
    ['* a\n* b\n', 'a', '* aX\n* b\n'],
    ['- a\n\n- b\n', 'a', '- aX\n\n- b\n'],
    ['Go to https://example.com now.\n', 'now', 'Go to https://example.com nowX.\n'],
    ['- [ ] task\n- [X] done\n', 'task', '- [ ] taskX\n- [X] done\n'],
    ['1. a\n1. b\n1. c\n', 'b', '1. a\n1. bX\n1. c\n'],
    ['- a\n    - b\n        - c\n', 'b', '- a\n    - bX\n        - c\n'],
    ['|a|b|\n|-|-|\n|1|2|\n|3|4|\n', '3', '|a|b|\n|-|-|\n|1|2|\n| 3X | 4 |\n'],
    ['Words _soft_ and __strong__ and \\_low\\_ end.\n', 'end', 'Words _soft_ and __strong__ and \\_low\\_ endX.\n'],
    ['a line\nand another\nand more\n', 'another', 'a line\nand anotherX\nand more\n'],
    ['Code `# ` stays.\n', 'stays', 'Code `# ` staysX.\n'],
  ])('%j', (text, after, saved) => expect(type(text, after)).toBe(saved))

  it('has a backslash only where a typed tag needs it', () => {
    expect(type('Use snake_case.\n', 'case', ' or <name>')).toBe('Use snake_case or \\<name>.\n')
    expect(type('```\na\n```\n', 'a', '<b>')).toBe('```\na<b>\n```\n')
  })

  it('keeps a typed bar inside its table cell', () => {
    expect(type('| a |\n| --- |\n| b |\n', 'b', '|c')).toBe('| a |\n| --- |\n| b\\|c |\n')
  })

  it('keeps typed signs as text', () => {
    for (const typed of ['*a*', '<b>', '# a', '- a', '1. a', '> a', '`a`', '[a](b)', '---', '&amp;', '| a |', '~~a~~', '\\*']) {
      const editor = edit('x\n')
      editor.dispatch(editor.state.tr.insertText(typed, 1, 2))
      const [paragraph, ...others] = treeOf(editor.save()).children
      expect(others).toEqual([])
      expect(paragraph).toMatchObject({ type: 'paragraph', children: [{ type: 'text', value: typed }] })
    }
  })
})

describe('line endings', () => {
  it('keeps the byte order mark and the line endings of each line', () => {
    const text = '\uFEFF# A\r\n\r\nOne.\n\nTwo.\r\n\r\nThree.\n'
    expect(type(text, 'One')).toBe('\uFEFF# A\r\n\r\nOneX.\n\nTwo.\r\n\r\nThree.\n')
    expect(type(text, '', 'X')).toBe('\uFEFF# XA\r\n\r\nOne.\n\nTwo.\r\n\r\nThree.\n')
    expect(type('One\r\ntwo\r\n', 'two')).toBe('One\r\ntwoX\r\n')
  })

  it('keeps untouched lines after an undo that follows another edit', () => {
    const text = 'One.\r\n\r\nTwo.\n\nThree.\r\n'
    const editor = edit(text)
    const second = editor.state.doc.child(0).nodeSize
    editor.dispatch(editor.state.tr.insertText('X', 1))
    editor.dispatch(editor.state.tr.delete(second + 1, second + 1 + editor.state.doc.child(1).nodeSize))
    undo(editor.state, editor.dispatch)
    undo(editor.state, editor.dispatch)
    expect(editor.save()).toBe(text)
  })
})

describe('blocks', () => {
  const text = '# A\n\n\nOne _soft_.\n\n* a\n* b\n\n\n\nEnd.\n'

  it('move with their own text', () => {
    const editor = edit(text)
    const [head, one, list, end] = editor.state.doc.children
    editor.dispatch(editor.state.tr.replaceWith(0, editor.state.doc.content.size, Fragment.from([head, list, one, end])))
    expect(editor.save()).toBe('# A\n\n* a\n* b\n\nOne _soft_.\n\nEnd.\n')
  })

  it('leave no trace when deleted', () => {
    const editor = edit(text)
    const [head, one] = editor.state.doc.children
    editor.dispatch(editor.state.tr.delete(head.nodeSize, head.nodeSize + one.nodeSize))
    expect(editor.save()).toBe('# A\n\n* a\n* b\n\n\n\nEnd.\n')
  })

  it('split in two', () => {
    const editor = edit('One two.\n\n_Next_\n')
    editor.dispatch(editor.state.tr.split(4).setNodeAttribute(5, 'block', null))
    expect(editor.save()).toBe('One\n\ntwo.\n\n_Next_\n')
  })

  it('come between two others', () => {
    const editor = edit(text)
    const paragraph = schema.nodes.paragraph.create(null, schema.text('New.'))
    editor.dispatch(editor.state.tr.insert(editor.state.doc.child(0).nodeSize, paragraph))
    expect(editor.save()).toBe('# A\n\nNew.\n\nOne _soft_.\n\n* a\n* b\n\n\n\nEnd.\n')
  })

  it('stay two lists when the text between them goes', () => {
    const editor = edit('- a\n- b\n\nText.\n\n- c\n- d\n')
    const [list, one] = editor.state.doc.children
    editor.dispatch(editor.state.tr.delete(list.nodeSize, list.nodeSize + one.nodeSize))
    const saved = editor.save()
    expect(saved).toBe('- a\n- b\n\n* c\n* d\n')
    expect(types(saved)).toEqual(['bulletList', 'bulletList'])
  })

  it('keep a source block below a list, when what stood between them goes or joins the list', () => {
    for (const [source, saved] of [
      ['   ```bash\n   npm test\n   ```', '```bash\nnpm test\n```'],
      ['  <div>\n    keep me\n  </div>', '<div>\n  keep me\n</div>'],
      ['  ![A](a.png)', '![A](a.png)'],
    ]) {
      const editor = edit(`- Install\n- Run\n\nThen:\n\n${source}\n\nEnd.\n`)
      const { doc, tr } = editor.state
      editor.dispatch(tr.delete(doc.child(0).nodeSize, doc.child(0).nodeSize + doc.child(1).nodeSize))
      expect(editor.save()).toBe(`- Install\n- Run\n\n${saved}\n\nEnd.\n`)
    }
  })

  it('keep the note links of a line that is joined to them', () => {
    for (const above of ['<!-- a -->', '```\na\n```']) {
      const editor = edit(`${above}\n\nSee **the** [[Note|words]]\nhere.\n`)
      const [first, second] = editor.state.doc.children
      const end = first.nodeSize
      expect(second.type.name).toBe('paragraph')
      editor.dispatch(editor.state.tr.delete(end - 1, end + 1))
      expect(editor.save()).toContain('[[Note|words]]\nhere.')
    }
  })

  it('never join a source block by Backspace', () => {
    const editor = edit('<!-- a -->\n\nSee [[Note]].\n')
    const start = editor.state.doc.child(0).nodeSize + 1
    editor.dispatch(editor.state.tr.setSelection(TextSelection.create(editor.state.doc, start)))
    joinBackward(editor.state, editor.dispatch)
    expect(editor.save()).toBe('<!-- a -->\n\nSee [[Note]].\n')
  })
})

it('writes a link definition above an underlined heading once', () => {
  for (const definitions of ['[ref]: https://e.com', '[ref]: https://e.com\n[b]: https://b.com "B"']) {
    const text = `See [ref].\n\n${definitions}\nTitle\n===\n\nEnd.\n`
    const editor = edit(text)
    expect(editor.save()).toBe(text)
    const { doc, tr } = editor.state
    editor.dispatch(tr.insertText(' More', doc.content.size - 1))
    expect(editor.save()).toBe(text.replace('End.', 'End. More'))
  }
})

it('gives an empty file no final line break, and keeps that of others', () => {
  const start = (text: string) => {
    const editor = edit(text)
    editor.dispatch(editor.state.tr.insertText('Hello', 1))
    return editor.save()
  }
  expect(start('')).toBe('Hello')
  expect(start('\n')).toBe('Hello\n')
})

// `writeBlock` replaces this method to write text without backslashes. An update of tiptap may rename it.
it('replaces a method that tiptap still has', () => {
  expect(MarkdownManager.prototype).toHaveProperty('encodeTextForMarkdown')
  expect(type('a_b c\n', 'c')).toBe('a_b cX\n')
})

it('shows the properties without the lines around them, and writes those back', () => {
  const text = '---\ntitle: One\n---\n\nText\n'
  const [properties] = openMarkdown(text).content.content!
  expect(properties.content).toEqual([{ type: 'text', text: 'title: One' }])
  expect(type(text, 'One')).toBe('---\ntitle: OneX\n---\n\nText\n')

  // An empty line at their start would turn them into text.
  const editor = edit(text)
  editor.dispatch(editor.state.tr.insertText('\n', 1))
  expect(editor.save()).toBe(text)
  editor.dispatch(editor.state.tr.delete(1, editor.state.doc.firstChild!.nodeSize - 1))
  expect(editor.save()).not.toContain('---')
})
