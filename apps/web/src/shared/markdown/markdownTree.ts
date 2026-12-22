import type { Paragraph, PhrasingContent, Root } from 'mdast'
import { fromMarkdown } from 'mdast-util-from-markdown'
import { gfmFromMarkdown } from 'mdast-util-gfm'
import { gfm } from 'micromark-extension-gfm'

/** The same reading of a file as the preview. */
export const treeOf = (text: string): Root =>
  fromMarkdown(text, { extensions: [gfm()], mdastExtensions: [gfmFromMarkdown()] })

const findAddresses = gfmFromMarkdown().flatMap(({ transforms }) => transforms ?? [])

export type Part = { text: string; href?: string }

const linkIn = (children: PhrasingContent[]): (Required<Part> & { inSource: boolean }) | undefined => {
  const link = children.find((node) => node.type === 'link')
  const words = link?.children[0]
  // What is found in the words only after reading has no place in the file.
  return words?.type === 'text' ? { text: words.value, href: link!.url, inSource: !!link!.position } : undefined
}

/** The address at the start of a piece of a file, with the sign before it. No sign in it is formatting. */
export function readAddress(before: string, source: string): Required<Part> | undefined {
  const [first] = treeOf((before && `\\${before}`) + source).children
  const link = first?.type === 'paragraph' ? linkIn(first.children) : undefined
  return link?.inSource && source.startsWith(link.text) ? link : undefined
}

/** Cuts plain text at the addresses that Markdown reads as links by themselves. */
export const withAddresses = (text: string): Part[] =>
  // These end an address.
  text.split(/([\s<]+)/).flatMap((word) => {
    const parts: Part[] = []
    for (let rest = word; rest; ) {
      const paragraph: Paragraph = { type: 'paragraph', children: [{ type: 'text', value: rest }] }
      if (/:\/\/|@|www\./i.test(rest)) for (const find of findAddresses) find({ type: 'root', children: [paragraph] })
      const found = linkIn(paragraph.children)
      const at = found ? rest.indexOf(found.text) : rest.length
      if (at) parts.push({ text: rest.slice(0, at) })
      if (!found) break
      const { text, href } = readAddress(rest.slice(0, at).slice(-1), rest.slice(at)) ?? found
      parts.push({ text, href })
      rest = rest.slice(at + text.length)
    }
    return parts
  })
