import type { ElementContent, RootContent } from 'hast'

export type CodeNode = RootContent
type Line = { indent: number; children: CodeNode[] }

/** Deeper than this, a wrapped line would have no room left on a phone. */
const MAX_INDENT = 16

/** Cuts coloured code into its lines, without the line breaks. `indent` is where the rest of a wrapped line starts, in characters. */
export const cutLines = (nodes: CodeNode[]): Line[] =>
  cut(nodes).map((children) => {
    const [start] = /^[ -]*/.exec(children.map(textOf).join(''))!
    return { indent: Math.min(start.length + 2, MAX_INDENT), children }
  })

function cut<T extends CodeNode>(nodes: T[]): T[][] {
  const lines: T[][] = [[]]
  for (const node of nodes) {
    const parts: T[] =
      node.type === 'text'
        ? node.value.split('\n').map((value) => ({ ...node, value }))
        : node.type === 'element'
          ? cut<ElementContent>(node.children).map((children) => ({ ...node, children }))
          : [node]
    parts.forEach((part, i) => {
      if (i) lines.push([])
      lines.at(-1)!.push(part)
    })
  }
  return lines
}

const textOf = (node: CodeNode): string =>
  node.type === 'text' ? node.value : node.type === 'element' ? node.children.map(textOf).join('') : ''
