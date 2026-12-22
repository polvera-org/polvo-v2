import { getSchema, type JSONContent } from '@tiptap/core'
import type { Nodes } from 'mdast'
import { describe, expect, it } from 'vitest'
import { openMarkdown, saveMarkdown } from './markdownDocument'
import { markdownExtensions } from './markdownExtensions'
import { readBlock, writeSafely } from './markdownText'
import { treeOf, withAddresses } from './markdownTree'

const schema = getSchema(markdownExtensions)
const words = (text: string, ...marks: string[]): JSONContent => ({ type: 'text', text, marks: marks.map((type) => ({ type })) })
const paragraph = (...content: JSONContent[]): JSONContent => ({ type: 'paragraph', content })
const cell = (type: string, text: string) => ({ type, content: [paragraph(words(text))] })
const table = (address: string) => ({
  type: 'table',
  content: [
    { type: 'tableRow', content: [cell('tableHeader', 'a'), cell('tableHeader', 'b')] },
    { type: 'tableRow', content: [cell('tableCell', address), cell('tableCell', 'x')] },
  ],
})

/** What is saved when an editor holds this block, which came from no file. */
function save(block: JSONContent) {
  const empty = openMarkdown('')
  const doc = schema.nodeFromJSON({ type: 'doc', content: [block] })
  return saveMarkdown(doc, empty, schema.nodeFromJSON(empty.content))
}

const linksOf = (node: Nodes): string[] =>
  node.type === 'link' ? [node.url] : 'children' in node ? node.children.flatMap(linksOf) : []

/** The words of a block with their marks and addresses. An address has its link, also where the editor has none yet. */
const look = (block: JSONContent | null) => {
  const found: string[] = []
  if (block)
    schema.nodeFromJSON(block).descendants((node) => {
      if (!node.isText) return
      const marks = node.marks.map(({ type, attrs }) => (type.name === 'link' ? attrs.href : type.name)).sort()
      const parts = marks.some((mark) => /:/.test(mark)) ? [{ text: node.text!, href: undefined }] : withAddresses(node.text!)
      for (const { text, href } of parts) {
        const looks = [...marks, ...(href ? [href] : [])].sort().join()
        const last = found.at(-1)?.split('\0')
        if (last?.[1] === looks) found[found.length - 1] = `${last[0]}${text}\0${looks}`
        else found.push(`${text}\0${looks}`)
      }
    })
  return found
}

/** Saves the block, and opens the file again: the same words, no Markdown source, and the same bytes when saved. */
function again(block: JSONContent) {
  const safe = writeSafely(block)
  expect(look(readBlock(safe, treeOf(safe).children[0])), safe).toEqual(look(block))
  const text = save(block)
  const file = openMarkdown(text)
  const doc = schema.nodeFromJSON(file.content)
  const shown = schema.nodeFromJSON({ type: 'doc', content: [block] })
  expect(doc.firstChild!.type.name, text).toBe(block.type)
  expect(doc.textBetween(0, doc.content.size, '\n'), text).toBe(shown.textBetween(0, shown.content.size, '\n'))
  expect(saveMarkdown(doc, file, doc)).toBe(text)
  // Also when it is written anew, and not only copied from the file.
  expect(save({ ...file.content.content![0], attrs: { ...file.content.content![0].attrs, block: null } })).toBe(text)
  return { text, links: linksOf(treeOf(text)) }
}

describe('An address in the words', () => {
  it.each([
    ['go https://example.com/a_b_c now', ['https://example.com/a_b_c']],
    ['https://a.b/c&copy=1 x', ['https://a.b/c&copy=1']],
    ['www.x.io/a_b', ['http://www.x.io/a_b']],
    ['see https://en.wikipedia.org/wiki/Foo_(bar)_baz.', ['https://en.wikipedia.org/wiki/Foo_(bar)_baz']],
    ['https://a.b/~me/*x*/~y~ x', ['https://a.b/~me/*x*/~y']],
    ['(https://a.b/c_d_e) and (see www.a.b/_c_).', ['https://a.b/c_d_e', 'http://www.a.b/_c']],
    ['At the end https://a.b/_c_d.', ['https://a.b/_c_d']],
    ['https://a.b/_x_y and https://c.d/_x_y, twice', ['https://a.b/_x_y', 'https://c.d/_x_y']],
    ['The __init__ of https://a.b/__init__.py and __main__', ['https://a.b/__init__.py']],
    ['Ask first_last_name@a.co or _x_@b.co.', ['mailto:first_last_name@a.co', 'mailto:_x_@b.co']],
    ['http://a.b/x[1]_y_[2] z', ['http://a.b/x[1]_y_[2']],
    ['Look!https://a.b/c_d now', ['https://a.b/c_d']],
    ['Wow!www.a.co/x_y_z', ['http://www.a.co/x_y_z']],
    ['Hey !me_a@a.co', ['mailto:me_a@a.co']],
    ['http://localhost:3000/a_b_c', ['http://localhost:3000/a_b_c']],
    ['http://intranet/My_page_x and http://host:4141/a_b', ['http://intranet/My_page_x', 'http://host:4141/a_b']],
    ['https://münchen.de/a_b_c', ['https://münchen.de/a_b_c']],
    ['https://my_host.co/x_y_z', []],
    ['看https://a.b/c_d_e', ['https://a.b/c_d_e']],
    ['詳細はhttps://a.b/c_d_e を', ['https://a.b/c_d_e']],
    ['😀https://a.b/c_d_e', ['https://a.b/c_d_e']],
    ['4https://a.b/c_d_e', ['https://a.b/c_d_e']],
    ['package.name and System.in_a_b', []],
  ])('is written as it is: %s', (text, links) => {
    const saved = again(paragraph(words(text)))
    expect(saved.links).toEqual(links)
    for (const link of links) expect(saved.text).toContain(link.replace(/^mailto:|^http:\/\/(?=www)/, ''))
  })

  it('is the same in bold, in a list and in a cell', () => {
    const text = 'https://a.b/a_b_c'
    expect(again(paragraph(words('so '), words(text, 'bold'), words(' x')))).toEqual({ text: `so **${text}** x`, links: [text] })
    expect(again({ type: 'bulletList', content: [{ type: 'listItem', content: [paragraph(words(text))] }] })).toEqual({
      text: `- ${text}`,
      links: [text],
    })
    expect(again(table(text)).text).toContain(`| ${text} |`)
    expect(again(table('https://a.b/c|d_e_f')).links).toEqual(['https://a.b/c|d_e_f'])
  })

  it.each([
    ['https://a.b/c\\|def', 'https://a.b/c|def'],
    ['www.a.b/x\\|y', 'http://www.a.b/x|y'],
    ['a\\|https://a.b/c_d_e\\|b x', 'https://a.b/c_d_e|b'],
    ['<https://a.b/c\\|def>', 'https://a.b/c|def'],
    ['[words](https://a.b/c\\|def)', 'https://a.b/c|def'],
    ['**https://a.b/c\\|d** and me@a.b\\|c', 'https://a.b/c|d'],
  ])('in a cell can have a `|`, and stays as it is when another cell is edited: %s', (address, link) => {
    const text = `| a | b |\n| --- | --- |\n| ${address} | z |\n`
    const file = openMarkdown(text)
    const doc = schema.nodeFromJSON(file.content)
    expect(doc.firstChild!.type.name).toBe('table')
    expect(linksOf(treeOf(text))[0]).toBe(link)
    expect(saveMarkdown(doc, file, doc)).toBe(text)
    const edited = schema.nodeFromJSON(JSON.parse(JSON.stringify(file.content).replace('"text":"z"', '"text":"new"')))
    const saved = saveMarkdown(edited, file, doc)
    expect(saved).toBe(text.replace('| z |', '| new |'))
    const next = openMarkdown(saved)
    const opened = schema.nodeFromJSON(next.content)
    expect(opened.eq(edited)).toBe(true)
    expect(saveMarkdown(opened, next, opened)).toBe(saved)
  })

  it('keeps its words and its end when letters or signs follow that Markdown would take in', () => {
    for (const block of [
      paragraph(words('https://a.b/c&copy;')),
      paragraph(words('https://a.b/c'), words('d', 'bold'), words('e')),
      paragraph(words('https://a.b/c\u00a0d')),
      paragraph(words('https://a.b/c<br>d')),
      paragraph(words('"https://a.b/_c_"')),
      paragraph(words('www.a.b/&lt;_x_')),
    ])
      again(block)
  })

  it('comes back whatever it is made of', { timeout: 30_000 }, () => {
    // The same made-up addresses each time.
    let seed = 7
    const pick = <T>(from: T[]) => from[(seed = (seed * 48271) % 2147483647) % from.length]
    const starts = ['https://a.b/', 'http://a-b.co/x', 'www.a.b/', 'https://a.b?q=', 'a_b@c.de', 'mailto:a_b@c.de', 'http://localhost', 'http://localhost:3000/', 'https://münchen.de/', 'https://my_host.co/', 'www.my_host.co/']
    const parts = ['a', 'b1', '_', '__', '*', '~', '~~', '(', ')', '[', ']', '&', '&amp;', '&copy', ';', '.', ',', '!', '|', '\\', '`', '=', '%20', '#', '/', "'", '"', ':', '$', '<', '>']
    const around = ['', ' ', '(', ')', ' _x_ ', '__init__ ', ' **', '. ', '"', '!', '\\', 'z', '4', 'é', '看', '😀', '[', '~', '~~', 'www.', ':', '|']
    for (let i = 0; i < 200; i++) {
      const address = pick(starts) + Array.from({ length: seed % 7 }, () => pick(parts)).join('')
      const text = `x ${pick(around)}${address}${pick([...around.map((sign) => `${sign}y`), ''])}`
      again(paragraph(words(text)))
      again(table(text))
    }
  })
})
