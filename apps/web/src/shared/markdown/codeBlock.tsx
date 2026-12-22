import type { Editor, NodeConfig } from '@tiptap/core'
import type { Node as EditorNode } from '@tiptap/pm/model'
import { Plugin } from '@tiptap/pm/state'
import { Decoration, DecorationSet } from '@tiptap/pm/view'
import { CopyButton } from '../../ui/CopyButton'
import { SearchSelect } from '../../ui/SearchSelect'
import { highlight, lowlight } from '../highlight'
import '../code.css'
import { add, withBar, type BarProps } from './blockBar'

/** The first word after a fence is the language. The others stay as they are. */
const languageOf = (info: string | null) => /^\S*/.exec(info ?? '')![0]

/** The text of a block of code. A line that was joined to it can bring note links and line breaks along. */
export const codeText = (node: EditorNode) =>
  node.textBetween(0, node.content.size, '', ({ type, attrs }) => (type.name === 'noteLink' ? `[[${attrs.inner}]]` : '\n'))

/** The text of a block with one sign for each position in it. */
const textByPosition = (node: EditorNode) =>
  node.textBetween(0, node.content.size, '', ({ type }) => (type.name === 'softBreak' ? '\n' : '\uFFFC'))

/** Longer code stays plain in the editor, where all its colours are drawn again for every key. */
const colourLimit = 30_000

type Part = { type: string; value?: string; children?: Part[]; properties?: { className?: string[] } }

const coloured = new WeakMap<EditorNode, [from: number, to: number, className: string][]>()

/** The coloured parts of a block, by position in it. Remembered, so only a block that changed is read again. */
function colours(node: EditorNode) {
  const known = coloured.get(node)
  if (known) return known
  const found: [number, number, string][] = []
  coloured.set(node, found)
  const text = textByPosition(node)
  const language = node.type.name === 'codeBlock' ? languageOf(node.attrs.language) : node.attrs.label === 'Properties' ? 'yaml' : ''
  let at = 0
  const visit = (part: Part, outer: string) => {
    const name = [outer, ...(part.properties?.className ?? [])].join(' ').trim()
    if (part.children) return part.children.forEach((child) => visit(child, name))
    const from = at
    at += part.value!.length
    if (name) found.push([from, at, name])
  }
  const tree = text.length <= colourLimit && highlight(text, language)
  if (tree) visit(tree, '')
  return found
}

const drawColours = (doc: EditorNode) => {
  const parts: Decoration[] = []
  doc.descendants((node, pos) => {
    if (/^(?:codeBlock|sourceBlock)$/.test(node.type.name))
      for (const [from, to, name] of colours(node)) parts.push(Decoration.inline(pos + 1 + from, pos + 1 + to, { class: name }))
    return !node.isTextblock
  })
  return DecorationSet.create(doc, parts)
}

/** The colours of code. They are no part of the text. */
export const codeColours: Plugin<DecorationSet> = new Plugin({
  state: {
    init: (_, { doc }) => drawColours(doc),
    apply: (change, colours) => (change.docChanged ? drawColours(change.doc) : colours),
  },
  props: { decorations: (state) => codeColours.getState(state) },
})

/** A fence is longer than any run of its own sign in the code. */
const renderCode: NonNullable<NodeConfig['renderMarkdown']> = (node, h) => {
  const code = h.renderChildren(node.content ?? [])
  const language: string = node.attrs?.language ?? ''
  const sign = language.includes('`') ? '~' : '`'
  const runs = (code.match(/`+|~+/g) ?? []).map((run) => (run[0] === sign ? run.length + 1 : 0))
  const fence = sign.repeat(Math.max(3, ...runs))
  return `${fence}${language}\n${code && code + '\n'}${fence}`
}

/** Moves the lines of the selection two spaces in or out. */
const indent = (editor: Editor, out: boolean) =>
  editor.commands.command(({ tr }) => {
    const { $from, $to, empty } = tr.selection
    const block = $from.parent
    if (block.type.name !== 'codeBlock' || !$from.sameParent($to)) return false
    if (empty && !out) return !!tr.insertText('  ')
    const text = textByPosition(block)
    const first = text.slice(0, $from.parentOffset).lastIndexOf('\n') + 1
    const starts = [first]
    for (let i = first; i < $to.parentOffset - 1; i++) if (text[i] === '\n') starts.push(i + 1)
    for (const start of starts.reverse()) {
      const at = $from.start() + start
      if (out) tr.delete(at, at + /^ {0,2}/.exec(text.slice(start, start + 2))![0].length)
      else tr.insert(at, block.type.schema.text('  '))
    }
    return true
  })

const isPlain = (language: string) => /^(?:|text|txt|plaintext)$/.test(language)
const languages = [
  { value: '', label: 'Plain text' },
  ...lowlight
    .listLanguages()
    .filter((name) => !isPlain(name))
    .sort()
    .map((name) => ({ value: name, label: name })),
]

/** Changes the first word after the fence. The others stay. An empty `name` is plain text. */
export function setLanguage(editor: Editor, pos: number, name: string) {
  const { attrs } = editor.state.doc.nodeAt(pos)!
  const info: string = attrs.language ?? ''
  const others = info.slice(languageOf(info).length)
  // Without a name for plain text, the next word would become the language.
  const language = (name || (others.trim() && 'text')) + others
  editor
    .chain()
    .focus(undefined, { scrollIntoView: false })
    .command(({ tr }) => !!tr.setNodeMarkup(pos, undefined, { ...attrs, language: language || null }))
    .run()
}

function CodeBar({ editor, getPos, info }: BarProps) {
  const written = languageOf(info)
  const language = isPlain(written) ? '' : written
  const known = languages.some(({ value }) => value === language)
  return (
    <>
      <SearchSelect
        compact
        label="Language"
        value={language}
        options={known ? languages : [...languages, { value: language, label: language }]}
        change={(name) => setLanguage(editor, getPos()!, name)}
        // Short names, such as `ts`.
        typed={(name) =>
          lowlight.registered(name) && !languages.some(({ value }) => value === name) ? { value: name, label: name } : undefined
        }
      />
      <CopyButton label="Copy code" text={() => codeText(editor.state.doc.nodeAt(getPos()!)!)} source={() => editor.view.nodeDOM(getPos()!)!.firstChild!} />
    </>
  )
}

const codeBlockView = withBar(CodeBar, (block) => {
  const pre = add(block, 'pre')
  pre.spellcheck = false
  return add(pre, 'code')
})

/** What we change in the block of code of the starter kit. */
export const codeBlock: Partial<NodeConfig> = {
  content: 'inline*',
  // Its keys go before those of a list around it or above it. Its rule for `pre` goes after that of a source block.
  priority: 150,
  addAttributes() {
    const { language } = this.parent!() as { language: { parseHTML: (element: HTMLElement) => string | null } }
    return {
      language: {
        ...language,
        rendered: true,
        // The class that tiptap writes holds only the first word.
        renderHTML: ({ language }) => (language ? { 'data-language': language } : {}),
        parseHTML: (element) => element.getAttribute('data-language') ?? language.parseHTML(element),
      },
    }
  },
  addKeyboardShortcuts() {
    return {
      ...this.parent?.(),
      Tab: () => indent(this.editor, false),
      'Shift-Tab': () => indent(this.editor, true),
    }
  },
  addNodeView: () => codeBlockView,
  renderMarkdown: renderCode,
}
