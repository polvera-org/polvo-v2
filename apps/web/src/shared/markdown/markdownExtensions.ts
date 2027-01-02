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
import type { Mark, MarkType, Node as EditorNode } from '@tiptap/pm/model'
import { Plugin, TextSelection } from '@tiptap/pm/state'
import { Mapping, ReplaceAroundStep } from '@tiptap/pm/transform'
import { isHistoryTransaction } from '@tiptap/pm/history'
import StarterKit from '@tiptap/starter-kit'
import { barAtCaret } from './blockBar'
import { blockAtCaret, isProperties, moveBlock, nextTo } from './blocks'
import { codeBlock, codeColours } from './codeBlock'
import { isWebAddress, linkAddress } from './links'
import { withAddresses } from './markdownTree'
import { readNoteLink } from './noteLink'
import { oneLine, tableExtensions } from './tables'

/** Marks the inside of a note link while tiptap reads a line. No text holds this character. */
export const noteLinkSign = '\uFDD0'

type Render = NonNullable<NodeConfig['renderMarkdown']>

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

const renderList: Render = (node, h) =>
  (node.content ?? []).map((item, i) => h.renderChild?.(item, i) ?? '').join(node.attrs?.loose ? '\n\n' : '\n')

function renderItem(sign: string, node: JSONContent, h: MarkdownRendererHelpers, indent = sign.length + 1) {
  let text = ''
  node.content?.forEach((child, i) => {
    const part = h.renderChild?.(child, i) ?? ''
    // Only a list and a code block can follow the line above without an empty line.
    const follows = !text || /^(?:(?:[-*+]|1[.)]) \S|```|~~~)/.test(part)
    // An item whose first line is empty can start with its code on the line of the sign.
    const first = !i || (!text && !sign.endsWith(']') && /^(?:```|~~~)/.test(part))
    if (part) text += (first ? '' : follows ? '\n' : '\n\n') + part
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

const listAttributes = () => ({
  /** `-`, `*` or `+`, and `.` or `)` for a numbered list. */
  marker: { default: null, rendered: false },
  /** With empty lines between the items. */
  loose: { default: false, rendered: false },
})

/** What we change in the parts of the starter kit. */
const changes: Record<string, object> = {
  paragraph: { renderMarkdown: renderParagraph },
  codeBlock,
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

/** Buttons and shortcuts that turn a block into another kind leave a source block as it is. Nothing gets above the properties, and below them there is always a line to write in. */
const KeepSource = Extension.create({
  name: 'keepSource',
  addProseMirrorPlugins: () => [
    new Plugin({
      filterTransaction: (tr) =>
        !(tr.docChanged && tr.doc.children.slice(1).some(isProperties)) &&
        !tr.steps.some((step, i) => {
          if (!(step instanceof ReplaceAroundStep)) return false
          const before = tr.docs[i].nodeAt(step.from)
          return before?.type.name === 'sourceBlock' && step.slice.content.firstChild?.type !== before.type
        }),
      appendTransaction: (_, before, { doc, tr, schema }) => {
        if (before.doc.childCount === 1 || doc.childCount > 1 || !isProperties(doc.firstChild)) return null
        tr.insert(doc.content.size, schema.nodes.paragraph.create())
        return tr.setSelection(TextSelection.atEnd(tr.doc))
      },
    }),
  ],
})

/** Alt, Shift and an arrow move the block with the caret. */
const MoveBlock = Extension.create({
  name: 'moveBlock',
  addKeyboardShortcuts() {
    const move = (step: -1 | 1) => () => {
      const { state, view } = this.editor
      const pos = blockAtCaret(state)
      if (pos === null) return false
      const to = nextTo(state.doc, pos, step)
      if (to !== null) view.dispatch(moveBlock(state.tr, pos, to).scrollIntoView())
      return true
    }
    return { 'Alt-Shift-ArrowUp': move(-1), 'Alt-Shift-ArrowDown': move(1) }
  },
})

/** How the words of an address look, and what stands before them in where they lead. */
const addressKinds: [scheme: string, looks: RegExp][] = [
  ['', /^(?:https?:\/\/|mailto:)\S*$/i],
  ['http://', /^www\.\S*$/i],
  ['mailto:', /^\S*@\S*$/],
]

/** The part of the words that is the address: a full stop after it is not. All of them while it is not finished. */
const addressIn = (words: string) => {
  const [first] = withAddresses(words)
  return first?.href ? first.text : words
}

/** A link whose words are its address leads where they say, also after they change. */
const AddressWords = Extension.create({
  name: 'addressWords',
  addProseMirrorPlugins: () => [
    new Plugin({
      // Undo and Redo give a document back as it was. Autolink would add to it. Tiptap would clear its
      // blocks if everything was selected and it has no text, and Undo could not go back past that.
      filterTransaction: (tr) => {
        if (isHistoryTransaction(tr)) tr.setMeta('preventAutolink', true).setMeta('preventClearDocument', true)
        return true
      },
      appendTransaction: (transactions, { doc: before }, { doc, tr, schema }) => {
        if (!transactions.some((transaction) => transaction.docChanged) || transactions.some(isHistoryTransaction)) return null
        const mapping = new Mapping()
        transactions.forEach((transaction) => mapping.appendMapping(transaction.mapping))
        const now = linksIn(doc, schema.marks.link)
        for (const old of linksIn(before, schema.marks.link)) {
          const from = mapping.map(old.from, 1)
          const to = mapping.map(old.to, -1)
          // Only a link whose words changed. Reading an address takes time.
          // A link that was cut in pieces keeps its target.
          const [link, cut] = now.filter((l) => l.to > from && l.from < to && l.words !== old.words && l.mark.eq(old.mark))
          if (!link || cut) continue
          const { href } = old.mark.attrs
          const kind = addressKinds.find(([scheme, looks]) => looks.test(old.words) && href === scheme + addressIn(old.words))
          if (!kind) continue
          const [scheme, looks] = kind
          if (!looks.test(link.words)) continue
          const next = scheme + addressIn(link.words)
          if (next === href) continue
          tr.removeMark(link.from, link.to, link.mark)
          tr.addMark(link.from, link.to, schema.marks.link.create({ ...link.mark.attrs, href: next }))
        }
        return tr.docChanged ? tr : null
      },
    }),
  ],
})

/** Each link of a document with its words, also where bold or italics cut it into pieces. */
function linksIn(doc: EditorNode, type: MarkType) {
  const links: { mark: Mark; words: string; from: number; to: number }[] = []
  doc.descendants((node, pos) => {
    const mark = node.isText && type.isInSet(node.marks)
    if (!mark) return
    const last = links.at(-1)
    if (last && last.to === pos && last.mark.eq(mark)) {
      last.words += node.text
      last.to += node.nodeSize
    } else links.push({ mark, words: node.text!, from: pos, to: pos + node.nodeSize })
  })
  return links
}

/** When an item leaves a numbered list, those below it count on from those above it. */
const KeepCounting = Extension.create({
  name: 'keepCounting',
  addProseMirrorPlugins: () => [
    new Plugin({
      appendTransaction: (transactions, { doc: before }, { doc, tr }) => {
        if (!transactions.some((transaction) => transaction.docChanged) || transactions.some(isHistoryTransaction)) return null
        // For each item that was not the first of its numbered list: the number of that list, and the items above it.
        const were = new Map<EditorNode, { above: readonly EditorNode[] }>()
        before.descendants((list) => {
          if (list.type.name !== 'orderedList') return
          list.forEach((item, _, i) => void (i && were.set(item, { above: list.children.slice(0, i) })))
        })
        const lists: { parent: EditorNode | null; start: number; items: readonly EditorNode[] }[] = []
        doc.descendants((list, pos, parent) => {
          if (list.type.name !== 'orderedList') return
          let { start } = list.attrs
          const was = were.get(list.firstChild!)
          if (was) {
            // The nearest list before this one that has some of those items. A copy of a list has them too.
            const above = lists.findLast((l) => l.parent === parent && l.items.some((item) => was.above.includes(item)))
            if (above) start = above.start + above.items.length
            if (start !== list.attrs.start) tr.setNodeAttribute(pos, 'start', start)
          }
          lists.push({ parent, start, items: list.children })
        })
        return tr.docChanged ? tr : null
      },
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

const TodoItem = TaskItem.extend({
  renderMarkdown: renderTaskItem,
  addInputRules: taskRules,
  addKeyboardShortcuts() {
    return {
      ...this.parent?.(),
      'Mod-Enter': () =>
        this.editor.commands.command(({ tr }) => {
          const { $from } = tr.selection
          let depth = $from.depth
          while (depth && $from.node(depth).type !== this.type) depth--
          return !!depth && !!tr.setNodeAttribute($from.before(depth), 'checked', !$from.node(depth).attrs.checked)
        }),
    }
  },
  addNodeView() {
    const draw = this.parent!()!
    return (props) => {
      const item = draw(props)
      const box = (item.dom as HTMLElement).querySelector('input')!
      // Tiptap also puts the focus in the text, which opens the keyboard of a phone.
      box.parentElement!.addEventListener(
        'change',
        (event) => {
          event.stopPropagation()
          const { view, getPos } = props
          view.dispatch(view.state.tr.setNodeAttribute(getPos()!, 'checked', box.checked))
          if (document.activeElement !== box && !matchMedia('(pointer: coarse)').matches) view.focus()
        },
        true,
      )
      return item
    }
  },
}).configure({
  nested: true,
  a11y: { checkboxLabel: (item) => item.firstChild!.textContent || 'To-do' },
})

export const markdownExtensions = [
  Document,
  Starter.configure({
    document: false,
    underline: false,
    link: {
      openOnClick: false,
      defaultProtocol: 'https',
      // An address over selected words is in `paste`.
      linkOnPaste: false,
      // `notes.md` is a file, and no website in Moldova.
      shouldAutoLink: (typed) => isWebAddress(linkAddress(typed) ?? ''),
    },
  }),
  TaskList.extend({ addAttributes: listAttributes, renderMarkdown: renderList }),
  TodoItem,
  ...tableExtensions,
  NoteLink,
  SoftBreak,
  SourceBlock,
  KeepSource,
  MoveBlock,
  AddressWords,
  KeepCounting,
  BlockNumber,
  Extension.create({ name: 'blockLooks', addProseMirrorPlugins: () => [barAtCaret, codeColours] }),
]
