import { closeHistory } from '@tiptap/pm/history'
import { Fragment, Slice, type Mark, type Node as EditorNode, type ResolvedPos, type Schema } from '@tiptap/pm/model'
import { Selection, TextSelection, type EditorState, type Transaction } from '@tiptap/pm/state'
import { isInTable } from '@tiptap/pm/tables'
import type { EditorView } from '@tiptap/pm/view'
import { asShown } from '../lineEndings'
import { codeText } from './codeBlock'
import { linkAddress } from './links'
import { openMarkdown, saveMarkdown } from './markdownDocument'
import { treeOf } from './markdownTree'

type Options = {
  /** Cmd or Ctrl, Shift and V. */
  plain: boolean
  /** Files cannot be pasted here. */
  refuse: () => void
}

/**
 * Pastes what the editor itself would paste differently: plain text is read as Markdown, but not in code. `slice` is
 * how the editor reads the clipboard. The result is `false` when it can paste that itself.
 */
export function paste(view: EditorView, { clipboardData }: ClipboardEvent, slice: Slice, { plain, refuse }: Options): boolean {
  if (!clipboardData) return false
  const { state } = view
  const { selection, schema } = state
  const text = asShown(clipboardData.getData('text/plain'))
  const html = clipboardData.getData('text/html')
  // One undo takes back the paste, and an address in it stays as it is written.
  const done = (tr: Transaction) => {
    view.dispatch(closeHistory(tr).setMeta('preventAutolink', true).setMeta('paste', true).scrollIntoView())
    return true
  }
  if (!text) {
    if (amount(slice.content) || (!html && !clipboardData.files.length)) return false
    refuse()
    return true
  }
  if (selection.$from.parent.type.spec.code) return done(state.tr.insertText(text))
  if (plain) return done(asWritten(state, text))

  const isWords = selection instanceof TextSelection && !selection.empty && selection.$from.sameParent(selection.$to)
  // `package.name` is no address here.
  const address = isWords && /^(?:https?:\/\/|mailto:|www\.)\S+$/i.test(text.trim()) && linkAddress(text)
  if (address)
    return done(state.tr.addMark(selection.from, selection.to, schema.marks.link.create({ href: address })))

  const editorData = clipboardData.getData('vscode-editor-data')
  if (isCode(editorData)) {
    const lines = text.replace(/\n+$/, '')
    // Tiptap makes a block of code in this language.
    if (lines.includes('\n') && !isInTable(state)) return false
    return done(asWritten(state, lines))
  }
  // A cell takes only the words, see `keepShape`.
  if (isInTable(state)) return !slice.size && done(asWritten(state, text))
  if (html && !editorData && amount(slice.content)) return false
  return done(asMarkdown(state, text) ?? asWritten(state, text))
}

/** Whether a code editor has copied code. It copies Markdown and plain text too. */
function isCode(editorData: string): boolean {
  try {
    const { mode } = JSON.parse(editorData)
    return !!mode && !/^(?:markdown|plaintext)$/.test(mode)
  } catch {
    return false
  }
}

const marksHere = ({ storedMarks, selection: { $from, $to, empty } }: EditorState) =>
  storedMarks ?? (empty ? $from.marks() : ($from.marksAcross($to) ?? []))

/** Puts text in letter by letter. Each line is a paragraph, or a part of the line in a cell. */
function asWritten(state: EditorState, text: string): Transaction {
  const lines = text.split(/\n+/)
  if (lines.length === 1 || isInTable(state)) return state.tr.insertText(text.replace(/\s*\n\s*/g, ' '))
  const { schema } = state
  const marks = marksHere(state)
  const paragraphs = lines.map((line) => schema.nodes.paragraph.create(null, line ? schema.text(line, marks) : null))
  return state.tr.replaceSelection(new Slice(Fragment.from(paragraphs), 1, 1))
}

/**
 * Puts text in as Markdown. The first and the last paragraph join the line with the caret. `null` when the text is
 * better, or safer, as it is written.
 */
function asMarkdown(state: EditorState, text: string): Transaction | null {
  const line = text.trim()
  const { schema } = state
  const { $from, $to } = state.selection
  const marks = marksHere(state)
  if (!line || marks.some(({ type }) => type.name === 'code')) return null
  const isLine = !line.includes('\n')
  try {
    const read = openMarkdown(isLine ? line : text)
    const nodes = schema.nodeFromJSON(read.content).content.content.map((node) =>
      node.attrs.label === 'Properties' ? sourceOf(schema, read.blocks[0]) : placeless(node),
    )
    if (isLine && besideText($from, $to)) {
      const [node] = nodes
      // A sign alone is no list or rule here, and `Vec<u8>` is no block.
      const unknown = node.type.name === 'sourceBlock' && treeOf(line).children[0]?.type === 'paragraph'
      if (!node.textContent || unknown) return null
    }
    const opens = nodes[0].type.name === 'paragraph'
    const closes = nodes.at(-1)!.type.name === 'paragraph'
    if (nodes.length === 1 && opens) nodes[0] = inMarks(nodes[0], marks)
    // The spaces around the words are part of the line.
    if (opens && $from.parentOffset) nodes[0] = withText(nodes[0], /^[ \t]*/.exec(text)![0], '')
    if (closes) nodes.push(withText(nodes.pop()!, '', /[ \t]*$/.exec(text)![0]))

    const { tr } = state
    const item = nodes.length === 1 && emptyItem($from, $to)
    if (item && nodes[0].firstChild?.type === item.type) {
      const end = $from.before(-1) + nodes[0].content.size
      tr.replaceWith($from.before(-1), $to.after(-1), nodes[0].content)
      tr.setSelection(Selection.near(tr.doc.resolve(end), -1))
    } else tr.replaceSelection(new Slice(Fragment.from(nodes), opens ? 1 : 0, closes ? 1 : 0))
    const expected = amount(state.doc.content) - amount(state.selection.content().content) + amount(Fragment.from(nodes))
    return amount(tr.doc.content) === expected ? tr : null
  } catch {
    return null
  }
}

/** Whether the line keeps other words when the selection is gone. */
const besideText = ($from: ResolvedPos, $to: ResolvedPos) => $from.parentOffset > 0 || $to.parentOffset < $to.parent.content.size

/** The item of a list that has nothing in it but the selection. */
function emptyItem($from: ResolvedPos, $to: ResolvedPos): EditorNode | null {
  const item = $from.depth > 1 && $from.sameParent($to) && !besideText($from, $to) ? $from.node(-1) : null
  return item?.childCount === 1 && /Item$/.test(item.type.name) ? item : null
}

/** How much there is to lose in a part of a document: its letters, pictures, links to notes and line breaks. */
function amount(content: Fragment): number {
  let size = 0
  content.descendants((node) => void (size += node.isText ? node.nodeSize : node.isLeaf ? 1 : 0))
  return size
}

const inMarks = (paragraph: EditorNode, marks: readonly Mark[]) =>
  paragraph.copy(Fragment.from(paragraph.content.content.map((node) => node.mark(node.marks.reduce((all, mark) => mark.addToSet(all), marks)))))

const withText = (paragraph: EditorNode, before: string, after: string) => {
  const spaces = (text: string) => Fragment.from(text ? paragraph.type.schema.text(text) : null)
  return paragraph.copy(spaces(before).append(paragraph.content).append(spaces(after)))
}

/** A block without its number in the file that it came from. */
const placeless = (node: EditorNode) =>
  'block' in node.attrs ? node.type.create({ ...node.attrs, block: null }, node.content, node.marks) : node

const sourceOf = (schema: Schema, text: string) => schema.nodes.sourceBlock.create(null, schema.text(text))

/** Properties only count at the top of a file. What is pasted of them is Markdown, with the lines around them. */
export function withoutProperties(slice: Slice): Slice {
  const { content, openStart, openEnd } = slice
  const isPart = content.childCount === 1 && openStart > 0
  let start = openStart
  const nodes = content.content.map((node, i) => {
    if (node.attrs.label !== 'Properties') return node
    if (isPart) return node.type.create(null, node.content)
    if (!i) start = 0
    return sourceOf(node.type.schema, `---\n${codeText(node)}\n---`)
  })
  return new Slice(Fragment.from(nodes), start, content.childCount === 1 && !isPart ? 0 : openEnd)
}

/** What another app gets as plain text: Markdown. For a part of one block it is empty, and the editor gives the words. */
export function copiedText({ content }: Slice): string {
  let parts = content
  while (parts.childCount === 1 && !parts.firstChild!.isTextblock && !parts.firstChild!.isLeaf) parts = parts.firstChild!.content
  const [first] = parts.content
  if (!first || first.isInline) return ''
  if (parts.childCount === 1) return first.type.spec.code ? codeText(first) : ''
  const { schema } = first.type
  const nodes = content.firstChild!.type.name === 'tableRow' ? [schema.nodes.table.create(null, content)] : content.content.map(placeless)
  return saveMarkdown(schema.nodes.doc.create(null, nodes), { content: {}, blocks: [], gaps: [''] }, schema.nodes.doc.create())
}
