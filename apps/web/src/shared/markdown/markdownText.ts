import { getSchema, type JSONContent } from '@tiptap/core'
import { MarkdownManager } from '@tiptap/markdown'
import type { Node as EditorNode } from '@tiptap/pm/model'
import type { List, Nodes, RootContent } from 'mdast'
import { oldLines } from '../lineEndings'
import { codeText } from './codeBlock'
import { markdownExtensions, noteLinkSign } from './markdownExtensions'
import { readAddress, treeOf, withAddresses } from './markdownTree'

export const schema = getSchema(markdownExtensions)

const careful = new MarkdownManager({ extensions: markdownExtensions })
// Its own reading ends an address elsewhere than the preview does.
const address = /^(?:https?:\/\/|www\.|(?:mailto:|xmpp:)?[\w+.-]+@)[^\s<]*/i
careful.instance.use({
  tokenizer: { url: () => undefined },
  extensions: [
    {
      name: 'link',
      level: 'inline',
      tokenizer(text, tokens) {
        const word = !this.lexer.state.inLink && address.exec(text)?.[0]
        const read = word && readAddress(tokens.at(-1)?.raw.slice(-1) ?? '', word)
        if (!read || !read.inSource) return
        const words = read.text.replaceAll('&', '&amp;')
        return { type: 'link', raw: read.text, href: read.href, text: words, tokens: [{ type: 'text', raw: read.text, text: words }] }
      },
    },
  ],
})
/**
 * Writes text as it is, where `careful` puts a backslash before every sign that could be formatting.
 * Only what looks like a tag gets one: text that is a tag is always shown as a source block.
 */
const light = new MarkdownManager({ extensions: markdownExtensions })
Object.assign(light, {
  encodeTextForMarkdown: (text: string, _: JSONContent, parent?: JSONContent) =>
    parent?.type === 'codeBlock' ? text : text.replace(/<(?=[a-z/!?])/gi, '\\<'),
})

/** Whether two parts of a file mean the same. How they are written can differ. */
export const sameTree = (a: Nodes[], b: Nodes[]) => a.length === b.length && plain(a) === plain(b)

const plain = (nodes: Nodes[]) =>
  JSON.stringify(nodes, (key, value) => {
    if (key === 'position' || key === 'spread' || value === null) return undefined
    if (!Array.isArray(value)) return value
    const parts: Nodes[] = []
    for (const node of value as Nodes[]) {
      const last = parts.at(-1)
      if (node?.type === 'text' && last?.type === 'text') last.value += node.value
      else parts.push(node?.type === 'text' ? { type: 'text', value: node.value } : node)
    }
    return parts
  })

/** The tree does not know note links, so `\[\[Note\]\]` looks the same to it as `[[Note]]`. */
const noteLinks = (text: string) => (text.match(/\[\[[^\]\n]+\]\]/g) ?? []).join('\n')

const sameMarkdown = (a: string, tree: Nodes[], b: string) =>
  noteLinks(a) === noteLinks(b) && sameTree(treeOf(a).children, tree)

/** One block of a file as a node of the editor, or null when the editor would change what it says. */
export function readBlock(text: string, tree: RootContent): JSONContent | null {
  try {
    const nodes = careful.parse(text).content ?? []
    // Tiptap cuts a to-do list at its empty lines.
    if (nodes.length !== 1 && !nodes.every((node) => node.type === 'taskList')) return null
    const [node] = fromTiptap({ ...nodes[0], content: nodes.flatMap((node) => node.content ?? []) })
    const lists = listsIn(node)
    listsOf(tree).forEach((list, i) => {
      const item = text.slice(list.position!.start.offset! - tree.position!.start.offset!)
      const marker = /^(?:\d+)?([-*+.)])/.exec(item)?.[1]
      if (!lists[i]) return
      lists[i].attrs = { ...lists[i].attrs, marker, loose: !!list.spread || list.children.some((child) => child.spread) }
      if (list.ordered) lists[i].attrs!.start = list.start
    })
    schema.nodeFromJSON({ type: 'doc', content: [node] }).check()
    return sameMarkdown(writeSafely(node), [tree], text) ? node : null
  } catch {
    return null
  }
}

const listsOf = (node: Nodes): List[] => [
  ...(node.type === 'list' ? [node] : []),
  ...('children' in node ? node.children.flatMap(listsOf) : []),
]
const listsIn = (node: JSONContent): JSONContent[] => [
  ...(/List$/.test(node.type ?? '') ? [node] : []),
  ...(node.content ?? []).flatMap(listsIn),
]

/**
 * Writes an edited block. Its text means exactly what the editor shows, has no needless backslashes, and keeps
 * every word that was not edited as it was in `original`.
 */
export function writeBlock(node: JSONContent, original?: { node: EditorNode; text: string }): string {
  const safe = writeSafely(node)
  const tree = treeOf(safe).children
  const tried = new Set<string>()
  let nicest: string | undefined
  // The nicest way first. Reading a long block takes time, so each text is read once.
  for (const writer of [light, careful]) {
    const text = write(writer, node)
    const before = original && original.node.type.name !== 'sourceBlock' && write(writer, original.node.toJSON())
    for (const separators of before ? [[lineBreak, spaces], [lineBreak], []] : [[]]) {
      const kept = before ? keepStyle(original!.text, before, text, separators) : text
      if (tried.has(kept)) continue
      if (sameMarkdown(kept, tree, safe)) {
        if (opensAgain(kept)) return kept
        nicest ??= kept
      }
      tried.add(kept)
    }
  }
  // Where no writing opens as blocks, as with an empty item above a sub-list, the file keeps its style.
  return nicest !== undefined && !opensAgain(safe) ? nicest : safe
}

/**
 * Tiptap reads some texts otherwise than the preview: a loose `**` before an address can pair up with a sign inside
 * it, and code in a list that is indented in the style of its file can end the list.
 */
const opensAgain = (text: string) =>
  !/:\/\/|@|www\.|\n[ \t]+(?:```|~~~)/i.test(text) || !!readBlock(text, treeOf(text).children[0])

const lineBreak = /(\n[\s>]*)/
const spaces = /([ \t]+)/

/** Puts the edit from `before` to `after` in `original`, which says the same as `before` in another style. */
function keepStyle(original: string, before: string, after: string, separators: RegExp[]): string {
  if (before === after) return original
  const [separator, ...finer] = separators
  if (!separator) return after
  // The odd parts are what stands between the pieces.
  const [old, was, now] = [original, before, after].map((text) => text.split(separator))
  if (old.length !== was.length) return after
  const pieces = (parts: string[]) => parts.filter((_, i) => i % 2 === 0)
  const from = oldLines(pieces(now), pieces(was))
  // A new line gets the indent that such lines have in the file.
  const indents = new Map<string, string>()
  if (separator === lineBreak)
    for (let i = 1; i < was.length; i += 2) if (!indents.has(was[i])) indents.set(was[i], old[i])
  return now
    .map((part, i) => {
      const at = Math.floor(i / 2)
      const j = from[at] * 2
      if (i % 2 === 0) return j >= 0 ? keepStyle(old[j], was[j], part, finer) : part
      const together = from[at + 1] === from[at] + 1
      return together && was[j + 1] === part ? old[j + 1] : (indents.get(part) ?? part)
    })
    .join('')
}

/** What must reach the file letter by letter stands in the text as a number between these. */
const verbatim = /\uFDD1(\d+)\uFDD1/g

/** The way that always means what the editor shows: where an address ends does not depend on what follows it. */
export const writeSafely = (node: JSONContent) => write(careful, node, false)

/** `bare` writes an address as it is, and not as a link with the address as its words. */
function write(writer: MarkdownManager, node: JSONContent, bare = true): string {
  const kept: string[] = []
  const text = writer.serialize({ type: 'doc', content: toTiptap(node, kept, bare) })
  // A `!` before a link would make it a picture.
  const link = /!(?=\uFDD1(\d+)\uFDD1)/g
  const marked = text.replace(link, (sign, i) => (/^\[(?!\[)/.test(kept[Number(i)]) ? '\\!' : sign))
  return marked.replace(verbatim, (_, i) => kept[Number(i)]).replace(/^\n+|\s+$/g, '')
}

/** Soft breaks, note links and addresses become text, so tiptap writes the marks around them in one piece. */
function toTiptap(node: JSONContent, kept: string[], bare: boolean, inCell = false): JSONContent[] {
  const text = (value: string) => ({ type: 'text', text: value, marks: node.marks })
  const keep = (value: string) => `\uFDD1${kept.push(inCell ? value.replaceAll('|', '\\|') : value) - 1}\uFDD1`
  if (node.type === 'softBreak') return [text('\n')]
  if (node.type === 'noteLink') return [text(keep(`[[${node.attrs!.inner}]]`))]
  const link = node.marks?.find((mark) => mark.type === 'link')?.attrs
  const address = (words: string, href: string) =>
    text(keep(bare ? words : `[${words.replace(signs, '\\$&')}](${href.replace(signs, '\\$&')})`))
  if (link && !link.title && [node.text, `http://${node.text}`, `mailto:${node.text}`].includes(link.href) && !isCode(node))
    return [{ ...address(node.text!, link.href), marks: node.marks!.filter((mark) => mark.type !== 'link') }]
  if (node.type === 'text' && !link && !isCode(node))
    return withAddresses(node.text!).map((part) =>
      part.href ? address(part.text, part.href) : text(bare ? part.text : part.text.replace(almostAddress, `$&${keep('\\')}`)),
    )
  const cell = inCell || /^table(?:Cell|Header)$/.test(node.type ?? '')
  if (!node.content) return [node]
  if (node.type === 'codeBlock') return [{ ...node, content: [{ type: 'text', text: codeText(schema.nodeFromJSON(node)) }] }]
  const content = joinText(node.content.flatMap((child) => toTiptap(child, kept, bare, cell)))
  return [{ ...node, content: joinText(content.map((child) => (isCode(child) ? codeSpan(child, cell) : child))) }]

  function codeSpan(child: JSONContent, inCell: boolean): JSONContent {
    const code = child.text!.replace(verbatim, (_, i) => kept[Number(i)])
    const sign = '`'.repeat(1 + Math.max(0, ...(code.match(/`+/g) ?? []).map((run) => run.length)))
    // One space at both ends is not part of the code.
    const space = /^`|`$|^\s.*\S.*\s$/s.test(code) ? ' ' : ''
    const written = sign + space + code + space + sign
    const text = `\uFDD1${kept.push(inCell ? written.replace(/(?<!\\)\|/g, '\\|') : written) - 1}\uFDD1`
    return { ...child, text, marks: child.marks!.filter((mark) => mark.type !== 'code') }
  }
}

/** What could be formatting inside a link. A cell has its own way for `|`. */
const signs = /[\\`*_~[\]()<>&]/g

/** `https://my_host.co` is no address, but a backslash before the `_` would make `https://my` one. */
const almostAddress = /https?(?=:\/\/)|www(?=\.)|[\w+.-](?=@)/gi

const isCode = (node: JSONContent) => node.type === 'text' && !!node.marks?.some((mark) => mark.type === 'code')

const joinText = (nodes: JSONContent[]) =>
  nodes.reduce<JSONContent[]>((all, node) => {
    const last = all.at(-1)
    const same = last?.type === 'text' && node.type === 'text' && marksOf(last) === marksOf(node)
    return same ? [...all.slice(0, -1), { ...last, text: last.text! + node.text! }] : [...all, node]
  }, [])
const marksOf = (node: JSONContent) => JSON.stringify(node.marks?.length ? node.marks : [])

const inlineNodes = new RegExp(`(${noteLinkSign}[^${noteLinkSign}]+${noteLinkSign}|[ \\t]*\\n[ \\t]*)`)

/** The other way: line breaks and note links in the text become nodes, and addresses become links. */
function fromTiptap(node: JSONContent): JSONContent[] {
  if (node.type === 'codeBlock') return [node]
  if (node.type !== 'text') return [{ ...node, content: node.content?.flatMap(fromTiptap) }]
  return node.text!.split(inlineNodes).flatMap((part, i): JSONContent[] => {
    if (!part) return []
    if (i % 2 === 0) {
      if (isCode(node) || node.marks?.some(({ type }) => type === 'link')) return [{ ...node, text: part }]
      return withAddresses(part).map(({ text, href }) => ({
        ...node,
        text,
        marks: href ? [{ type: 'link', attrs: { href } }, ...(node.marks ?? [])] : node.marks,
      }))
    }
    return part.startsWith(noteLinkSign)
      ? [{ type: 'noteLink', attrs: { inner: part.slice(1, -1) }, marks: node.marks }]
      : [{ type: 'softBreak', marks: node.marks }]
  })
}
