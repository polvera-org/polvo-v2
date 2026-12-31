import type { JSONContent } from '@tiptap/core'
import type { Node as EditorNode } from '@tiptap/pm/model'
import { splitFrontmatter } from './frontmatter'
import { codeText } from './codeBlock'
import { readBlock, sameTree, writeBlock } from './markdownText'
import { treeOf } from './markdownTree'

/** A file cut into blocks. `gaps[0] + blocks[0] + gaps[1] + … + gaps[n]` is always the whole text. */
export type OpenedMarkdown = { content: JSONContent; blocks: string[]; gaps: string[] }

/** Opens Markdown, with `\n` as its only line ending, for the editor. */
export function openMarkdown(text: string): OpenedMarkdown {
  const blocks: string[] = []
  const gaps: string[] = []
  const content: JSONContent[] = []
  let end = 0
  const add = (start: number, stop: number, node: JSONContent | null, label = 'Markdown', shown?: string) => {
    const block = blocks.length
    const source = text.slice(start, stop)
    gaps.push(text.slice(end, start))
    blocks.push(source)
    shown ??= source
    node ??= { type: 'sourceBlock', attrs: { label }, content: shown ? [{ type: 'text', text: shown }] : [] }
    content.push({ ...node, attrs: { ...node.attrs, block } })
    end = stop
  }

  const { frontmatter, yaml, body } = splitFrontmatter(text)
  // As in the preview, without the lines around them.
  if (yaml !== undefined) add(0, frontmatter.replace(/\n$/, '').length, null, 'Properties', yaml)
  // The parser does not count the mark that some files start with.
  const from = frontmatter.length + (body.startsWith('\uFEFF') ? 1 : 0)
  for (const node of treeOf(body).children) {
    let start = from + node.position!.start.offset!
    const stop = from + node.position!.end.offset!
    // The parser starts an underlined heading at the link definitions right above it, which have their own blocks.
    if (start < end) start = end + /^\s*/.exec(text.slice(end))![0].length
    const block = readBlock(text.slice(start, stop), node)
    // The indent of the first line is part of the block.
    while (start > end && /[ \t]/.test(text[start - 1])) start--
    add(start, stop, block)
  }
  gaps.push(text.slice(end))
  return { content: { type: 'doc', content: content.length ? content : [{ type: 'paragraph' }] }, blocks, gaps }
}

type Written = { block: number | null; clean: boolean; type: string; text: string }

/**
 * The text of the document in the editor. A block that is the same as when the file was opened, in `originals`,
 * is saved as its original text.
 */
export function saveMarkdown(doc: EditorNode, { blocks, gaps }: OpenedMarkdown, originals: EditorNode): string {
  const byBlock = new Map<number, EditorNode>()
  originals.forEach((node) => void (node.attrs.block !== null && byBlock.set(node.attrs.block, node)))

  const nodes: EditorNode[] = []
  // Properties only count at the top of a file.
  doc.forEach((node) => void (node.attrs.label === 'Properties' ? nodes.unshift(node) : nodes.push(node)))

  let text = ''
  let first: Written | undefined
  let last: Written | undefined
  for (const node of nodes) {
    const block: number | null = node.attrs.block
    const original = block === null ? undefined : byBlock.get(block)
    const clean = !!original?.eq(node)
    const next = {
      block,
      clean,
      type: node.type.name,
      text: clean ? blocks[block!] : written(node, original && { node: original, text: blocks[block!] }),
    }
    // An empty paragraph writes nothing.
    if (!next.text) continue
    if (!last) text = blocks.length ? gaps[0] : ''
    else {
      const end = fenceEnd(last.text)
      text += end
      last.text += end
      const neighbours = block !== null && last.block === block - 1
      const gap = neighbours ? gaps[block] : '\n\n'
      if ((neighbours && last.clean && clean) || apart(last, gap, next)) text += gap
      else {
        if (!apart(last, '\n\n', next)) {
          next.text = besideList(node, last.text)
          // With another marker it can run into the list below it.
          next.clean = false
        }
        text += '\n\n'
      }
    }
    text += next.text
    first ??= next
    last = next
  }
  // A file without any text keeps its line break.
  if (!blocks.length) return last ? text + (gaps[0].endsWith('\n') ? '\n' : '') : gaps[0]
  text += last ? gaps[blocks.length] : ''
  // A rule at the top would start properties if there is another one below.
  return first?.type === 'horizontalRule' && splitFrontmatter(text).frontmatter ? text.replace('---', '***') : text
}

/** Each change makes new nodes only for what changed, so the rest is written once. */
const texts = new WeakMap<EditorNode, string>()
function written(node: EditorNode, original?: { node: EditorNode; text: string }): string {
  let text = texts.get(node)
  if (node.type.name === 'sourceBlock') {
    const code = codeText(node)
    if (node.attrs.label !== 'Properties') return code
    // An empty line at their start would make them text.
    const yaml = code.replace(/^\s*\n/, '')
    return yaml.trim() && `---\n${yaml}\n---`
  }
  if (text === undefined) texts.set(node, (text = writeBlock(node.toJSON(), original)))
  return text
}

/** What closes a code fence that was never closed, and would take in all that comes to stand below it. */
function fenceEnd(block: string): string {
  const fence = /^ {0,3}(`{3,}(?=[^`\n]*$)|~{3,})/m.exec(block.split('\n', 1)[0])?.[1]
  if (!fence) return ''
  const closes = new RegExp(`^ {0,3}${fence}${fence[0]}*[ \\t]*$`)
  if (block.split('\n').slice(1).some((line) => closes.test(line))) return ''
  return block.endsWith('\n') ? fence : `\n${fence}`
}

/** Whether two blocks are still two, and the same, when `gap` stands between them. */
function apart(a: Written, gap: string, b: Written): boolean {
  // Only a list takes in what follows after an empty line.
  const list = /List$|^sourceBlock$/
  if (/\n[ \t]*\n/.test(gap) && !(list.test(a.type) && (list.test(b.type) || /^[ \t]/.test(b.text)))) return true
  return sameTree(treeOf(a.text + gap + b.text).children, [...treeOf(a.text).children, ...treeOf(b.text).children])
}

/** The text of a block that the list above it would take in: without its indent, or with another marker. */
function besideList(node: EditorNode, above: string): string {
  if (node.type.name === 'sourceBlock') {
    let source = codeText(node)
    const indent = /^ {0,3}(?! )/.exec(source)?.[0].length ?? 0
    source = source.replace(new RegExp(`^ {0,${indent}}`, 'gm'), '')
    const [list] = treeOf(source).children
    if (list?.type !== 'list') return source
    const marker = otherMarker(!!list.ordered, above)
    // Each item has its own sign, and only that changes.
    for (const item of list.children) {
      const at = item.position!.start.offset!
      const sign = at + /^\d*/.exec(source.slice(at))![0].length
      source = source.slice(0, sign) + marker + source.slice(sign + 1)
    }
    return source
  }
  const json = node.toJSON()
  if (!/List$/.test(node.type.name)) return writeBlock(json)
  const marker = otherMarker(node.type.name === 'orderedList', above)
  return writeBlock({ ...json, attrs: { ...json.attrs, marker } })
}

/** A sign for a list that the list `above` does not take in. */
const otherMarker = (ordered: boolean, above: string) =>
  ordered ? (/^\s*\d+\)/.test(above) ? '.' : ')') : /^\s*-/.test(above) ? '*' : '-'
