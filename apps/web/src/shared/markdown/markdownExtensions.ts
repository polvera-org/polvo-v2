import {
  Extension,
  InputRule,
  Node,
  mergeAttributes,
  nodePasteRule,
  type Editor,
  type JSONContent,
  type MarkdownParseHelpers,
  type MarkdownRendererHelpers,
  type MarkdownToken,
  type NodeConfig,
  type RenderContext,
} from '@tiptap/core'
import { TaskItem, TaskList } from '@tiptap/extension-list'
import { Table, TableCell, TableHeader, TableRow } from '@tiptap/extension-table'
import type { Node as EditorNode } from '@tiptap/pm/model'
import { Plugin } from '@tiptap/pm/state'
import { ReplaceAroundStep } from '@tiptap/pm/transform'
import StarterKit from '@tiptap/starter-kit'
import { readNoteLink } from './noteLink'

/** Marks the inside of a note link while tiptap reads a line. No text holds this character. */
export const noteLinkSign = '\uFDD0'

type Render = NonNullable<NodeConfig['renderMarkdown']>

const oneLine = (text: string) => text.replace(/\s*\n\s*/g, ' ').trim()

const renderParagraph: Render = (node, h) =>
  h
    .renderChildren(node.content ?? [])
    .trim()
    // An empty line would end the paragraph.
    .replace(/(?: {2}\n){2,}/g, (breaks) => breaks.replaceAll('  \n', '\\\n'))
    .replace(/\n[ \t]*(?=\n)/g, '')
    // Text that starts like a list, a heading, a quote or a rule stays text.
    .replace(/^([ \t]*)(?=(?:[-+]|#{1,6})(?:[ \t]|$)|>|(?:-+|=+)[ \t]*$)/gm, '$1\\')
    .replace(/^([ \t]*\d{1,9})(?=[.)](?:[ \t]|$))/gm, '$1\\')

const renderHeading: Render = (node, h) => {
  const text = oneLine(h.renderChildren(node.content ?? [])).replace(/(^|\s)(#+)$/, '$1\\$2')
  return text && '#'.repeat(node.attrs?.level ?? 1) + ' ' + text
}

/** A fence is longer than any run of its own sign in the code. */
const renderCode: Render = (node, h) => {
  const code = h.renderChildren(node.content ?? [])
  const language: string = node.attrs?.language ?? ''
  const sign = language.includes('`') ? '~' : '`'
  const runs = (code.match(/`+|~+/g) ?? []).map((run) => (run[0] === sign ? run.length + 1 : 0))
  const fence = sign.repeat(Math.max(3, ...runs))
  return `${fence}${language}\n${code && code + '\n'}${fence}`
}

const renderList: Render = (node, h) =>
  (node.content ?? []).map((item, i) => h.renderChild?.(item, i) ?? '').join(node.attrs?.loose ? '\n\n' : '\n')

function renderItem(sign: string, node: JSONContent, h: MarkdownRendererHelpers, indent = sign.length + 1) {
  let text = ''
  node.content?.forEach((child, i) => {
    const part = h.renderChild?.(child, i) ?? ''
    // Only a list and a code block can follow the line above without an empty line.
    const follows = !text || /^(?:(?:[-*+]|1[.)]) \S|```|~~~)/.test(part)
    if (part) text += (i ? (follows ? '\n' : '\n\n') : '') + part
  })
  return `${sign} ${text}`.replace(/\n(?!\n|$)/g, '\n' + ' '.repeat(indent)).trimEnd()
}

const renderListItem = (node: JSONContent, h: MarkdownRendererHelpers, context: RenderContext) => {
  const { marker, start } = context.meta?.parentAttrs ?? {}
  if (context.parentType !== 'orderedList') return renderItem(/^[*+]$/.test(marker) ? marker : '-', node, h)
  return renderItem((start ?? 1) + context.index + (marker === ')' ? ')' : '.'), node, h)
}

const renderTaskItem = (node: JSONContent, h: MarkdownRendererHelpers, context: RenderContext) => {
  const { marker } = context.meta?.parentAttrs ?? {}
  const sign = /^[*+]$/.test(marker) ? marker : '-'
  return renderItem(`${sign} [${node.attrs?.checked ? 'x' : ' '}]`, node, h, 2)
}

const renderTable: Render = (node, h) => {
  const row = (cells: string[]) => `| ${cells.join(' | ')} |`
  const [head, ...rows] = (node.content ?? []).map((line) =>
    row((line.content ?? []).map((cell) => oneLine(h.renderChildren(cell.content?.[0]?.content ?? [])).replaceAll('|', '\\|'))),
  )
  const signs: Record<string, string> = { left: ':--', center: ':-:', right: '--:' }
  const align = (node.content?.[0].content ?? []).map((cell) => signs[cell.attrs?.align] ?? '---')
  return [head, row(align), ...rows].join('\n')
}

const listAttributes = () => ({
  /** `-`, `*` or `+`, and `.` or `)` for a numbered list. */
  marker: { default: null, rendered: false },
  /** With empty lines between the items. */
  loose: { default: false, rendered: false },
})

/** What we change in the parts of the starter kit. */
const changes: Record<string, object> = {
  paragraph: { renderMarkdown: renderParagraph },
  heading: {
    renderMarkdown: renderHeading,
    // Before the rules that join it to the block above.
    priority: 200,
    addKeyboardShortcuts(this: { parent?: () => object; editor: Editor }) {
      const toText = () => {
        const { empty, $from } = this.editor.state.selection
        return empty && !$from.parentOffset && $from.parent.type.name === 'heading' && this.editor.commands.setParagraph()
      }
      return { ...this.parent?.(), Backspace: toText }
    },
  },
  codeBlock: { content: 'inline*', renderMarkdown: renderCode },
  // Code can be bold or a link too.
  code: { excludes: '' },
  bulletList: { addAttributes: listAttributes, renderMarkdown: renderList },
  orderedList: {
    addAttributes(this: { parent?: () => object }) {
      return { ...this.parent?.(), ...listAttributes() }
    },
    renderMarkdown: renderList,
    // Its own reading takes "A. Smith" for a list.
    markdownTokenizer: null,
    parseMarkdown: (token: MarkdownToken, h: MarkdownParseHelpers) =>
      token.ordered ? { type: 'orderedList', content: h.parseChildren(token.items ?? []) } : [],
  },
  listItem: { renderMarkdown: renderListItem },
  link: {
    renderMarkdown: (node: JSONContent, h: MarkdownRendererHelpers) => {
      const href = String(node.attrs?.href ?? '')
      const title = String(node.attrs?.title ?? '').replace(/["\\]/g, '\\$&')
      const target = !href || /[\s()<>]/.test(href) ? `<${href.replace(/[<>]/g, '\\$&')}>` : href
      return `[${h.renderChildren(node.content ?? [])}](${target}${title && ` "${title}"`})`
    },
  },
}

const Starter = StarterKit.extend({
  addExtensions() {
    return (this.parent?.() ?? []).map((extension) =>
      changes[extension.name] ? (extension as Node).extend(changes[extension.name]) : extension,
    )
  },
})

/** A cell holds one line of text, because Markdown cannot hold more. */
const cell = {
  content: 'paragraph',
  addKeyboardShortcuts(this: { editor: Editor }) {
    const inCell = () => this.editor.isActive('table')
    return { Enter: inCell, 'Shift-Enter': inCell, 'Mod-Enter': inCell }
  },
}

const Document = Node.create({
  name: 'doc',
  topNode: true,
  content: '(block | sourceBlock)+',
  renderMarkdown: (node, h) => h.renderChildren(node.content ?? [], '\n\n'),
})

/** `[[Note]]`, kept as it was written. */
const NoteLink = Node.create({
  name: 'noteLink',
  group: 'inline',
  inline: true,
  atom: true,
  addAttributes: () => ({
    inner: {
      default: '',
      parseHTML: (element) => element.getAttribute('data-note-link'),
      renderHTML: ({ inner }) => ({ 'data-note-link': inner }),
    },
  }),
  parseHTML: () => [{ tag: 'span[data-note-link]' }],
  renderHTML: ({ node, HTMLAttributes }) => {
    const { name, href, words } = readNoteLink(node.attrs.inner)
    return ['span', mergeAttributes(HTMLAttributes, { class: 'note-link', 'data-href': href }), name ? words : `[[${node.attrs.inner}]]`]
  },
  renderText: ({ node }) => `[[${node.attrs.inner}]]`,
  markdownTokenizer: {
    name: 'noteLink',
    level: 'inline',
    start: '[[',
    tokenize: (text) => {
      const match = /^\[\[([^\]\n]+)\]\]/.exec(text)
      return match ? { type: 'noteLink', raw: match[0], text: match[1] } : undefined
    },
  },
  // As text, so it keeps the bold or the link around it. See `fromTiptap`.
  parseMarkdown: (token) => ({ type: 'text', text: noteLinkSign + token.text + noteLinkSign }),
  addInputRules() {
    return [
      new InputRule({
        find: /\[\[([^[\]\n]+)\]\]$/,
        handler: ({ state, range, match }) => {
          const marks = state.storedMarks ?? state.selection.$from.marks()
          state.tr.replaceWith(range.from, range.to, this.type.create({ inner: match[1] }, null, marks))
        },
      }),
    ]
  },
  addPasteRules() {
    return [
      nodePasteRule({
        find: /\[\[([^[\]\n]+)\]\]/g,
        type: this.type,
        getAttributes: (match) => ({ inner: match[1] }),
      }),
    ]
  },
})

/** A line break inside a paragraph. It shows as a space, as in the preview, and is kept. */
const SoftBreak = Node.create({
  name: 'softBreak',
  group: 'inline',
  inline: true,
  atom: true,
  selectable: false,
  parseHTML: () => [{ tag: 'span[data-soft-break]' }],
  renderHTML: () => ['span', { 'data-soft-break': '' }, ' '],
  renderText: () => ' ',
})

/** The text of a block of code. A line that was joined to it can bring note links and line breaks along. */
export const codeText = (node: EditorNode) =>
  node.textBetween(0, node.content.size, '', ({ type, attrs }) => (type.name === 'noteLink' ? `[[${attrs.inner}]]` : '\n'))

/** A block that the editor cannot show without changing it: its Markdown, to edit as text. */
const SourceBlock = Node.create({
  name: 'sourceBlock',
  // Not in the group `block`, so it never lands inside a list or a quote.
  content: 'inline*',
  marks: '',
  code: true,
  defining: true,
  // A block next to it never joins it, which would drop its links.
  isolating: true,
  // Before the rule of a code block, which is a `pre` too.
  priority: 200,
  addAttributes: () => ({
    label: {
      default: 'Markdown',
      parseHTML: (element) => element.getAttribute('data-source'),
      renderHTML: ({ label }) => ({ 'data-source': label }),
    },
  }),
  parseHTML: () => [{ tag: 'pre[data-source]', preserveWhitespace: 'full' }],
  renderHTML: ({ HTMLAttributes }) => ['pre', mergeAttributes(HTMLAttributes, { spellcheck: 'false' }), ['code', 0]],
  addKeyboardShortcuts() {
    return {
      Backspace: () => {
        const { empty, $from } = this.editor.state.selection
        return empty && $from.parent.type === this.type && !$from.parent.childCount
          ? this.editor.commands.deleteNode(this.type)
          : false
      },
    }
  },
})

/** Buttons and shortcuts that turn a block into another kind leave a source block as it is. */
const KeepSource = Extension.create({
  name: 'keepSource',
  addProseMirrorPlugins: () => [
    new Plugin({
      filterTransaction: (tr) =>
        !tr.steps.some((step, i) => {
          if (!(step instanceof ReplaceAroundStep)) return false
          const before = tr.docs[i].nodeAt(step.from)
          return before?.type.name === 'sourceBlock' && step.slice.content.firstChild?.type !== before.type
        }),
    }),
  ],
})

/** The number of the block in the file that a node was made from. */
const BlockNumber = Extension.create({
  name: 'blockNumber',
  addGlobalAttributes: () => [
    {
      types: [
        'paragraph',
        'heading',
        'bulletList',
        'orderedList',
        'taskList',
        'blockquote',
        'codeBlock',
        'horizontalRule',
        'table',
        'sourceBlock',
      ],
      attributes: { block: { default: null, rendered: false, keepOnSplit: false } },
    },
  ],
})

/** `[ ] ` starts a to-do list, also after the `- ` that has just started a list of dots. */
function taskRules(this: { parent?: () => InputRule[] }) {
  return [
    ...(this.parent?.() ?? []),
    new InputRule({
      find: /^\[([ x])\]\s$/,
      handler: ({ state, range, match, chain }) => {
        const { $from } = state.selection
        const list = $from.depth > 2 && $from.node(-2)
        if (!list || list.type.name !== 'bulletList' || list.childCount > 1) return null
        chain().deleteRange(range).toggleTaskList().updateAttributes('taskItem', { checked: match[1] === 'x' }).run()
      },
    }),
  ]
}

export const markdownExtensions = [
  Document,
  Starter.configure({ document: false, underline: false, link: { openOnClick: false } }),
  TaskList.extend({ addAttributes: listAttributes, renderMarkdown: renderList }),
  TaskItem.extend({ renderMarkdown: renderTaskItem, addInputRules: taskRules }).configure({ nested: true }),
  Table.extend({ renderMarkdown: renderTable }),
  TableRow,
  TableHeader.extend(cell),
  TableCell.extend(cell),
  NoteLink,
  SoftBreak,
  SourceBlock,
  KeepSource,
  BlockNumber,
]
