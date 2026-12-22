import type { Nodes, Root } from 'mdast'
import { fromMarkdown } from 'mdast-util-from-markdown'
import { gfmFromMarkdown } from 'mdast-util-gfm'
import { gfm } from 'micromark-extension-gfm'

/** The same reading of a file as the preview. */
export const treeOf = (text: string): Root => {
  const root = fromMarkdown(text, { extensions: [gfm()], mdastExtensions: [gfmFromMarkdown()] })
  if (text.includes('\\|')) readPipes(root, text)
  return root
}

/** In a cell `\|` is always a `|`. The parser forgets that in an address that stands there by itself. */
function readPipes(node: Nodes, text: string, inCell = false) {
  if (inCell && node.type === 'link' && node.position && text[node.position.start.offset!] !== '[') {
    node.url = node.url.replaceAll('\\|', '|')
    for (const child of node.children) if (child.type === 'text') child.value = child.value.replaceAll('\\|', '|')
  } else if ('children' in node) for (const child of node.children) readPipes(child, text, inCell || node.type === 'tableCell')
}

export type Part = { text: string; href?: string }

/** Where an address can start. The reading of a file decides whether one does. */
const start = /https?:\/\/|www\.|(?<![\w+.-])(?:mailto:|xmpp:)?[\w+.-]+@/gi

/**
 * The address at the start of `text`, as it is read in a file where no sign in it is formatting. `before` is the
 * sign before it. One that is found only in the words, after the reading, is not `inSource`.
 */
export function readAddress(before: string, text: string): (Required<Part> & { inSource: boolean }) | undefined {
  // A space at the start is dropped.
  const sign = before.trim()
  const [first] = treeOf(sign.replace(/[!-/:-@[-`{-~]/, '\\$&') + text).children
  if (first?.type !== 'paragraph') return
  const [other, link] = sign ? first.children : [undefined, first.children[0]]
  if (link?.type !== 'link' || (other && (other.type !== 'text' || other.value !== sign))) return
  const [words] = link.children
  if (words?.type !== 'text' || !text.startsWith(words.value)) return
  return { text: words.value, href: link.url, inSource: !!link.position }
}

/** Cuts plain text at the addresses that Markdown reads as links by themselves. */
export const withAddresses = (text: string): Part[] =>
  // These end an address.
  text.split(/([\s<]+)/).flatMap((word) => {
    const parts: Part[] = []
    let from = 0
    for (const { index } of word.matchAll(start)) {
      const address = index >= from && readAddress(word.slice(0, index).slice(-1), word.slice(index))
      if (!address) continue
      if (index > from) parts.push({ text: word.slice(from, index) })
      parts.push({ text: address.text, href: address.href })
      from = index + address.text.length
    }
    return from < word.length ? [...parts, { text: word.slice(from) }] : parts
  })
