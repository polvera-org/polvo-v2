import { expect, test } from 'vitest'
import { cutLines, type CodeNode } from './codeLines'
import { highlight } from './highlight'

const textOf = (node: CodeNode): string =>
  node.type === 'text' ? node.value : node.type === 'element' ? node.children.map(textOf).join('') : ''
const read = (nodes: CodeNode[]) =>
  cutLines(nodes).map(({ indent, children }) => [indent, children.map(textOf).join('')])

test('every line is cut out, and its rest starts to the right of it', () => {
  expect(read([{ type: 'text', value: 'steps:\n  - id: a\n\n    task: b' }])).toEqual([
    [2, 'steps:'],
    [6, '  - id: a'],
    [2, ''],
    [6, '    task: b'],
  ])
  expect(read([{ type: 'text', value: `${' '.repeat(300)}far` }])[0][0]).toBe(16)
})

test('a colour that goes over several lines stays on each of them', () => {
  const text = 'task: |\n  Say hello.\n  key: value\nnext: 1\n'
  const lines = cutLines(highlight(text, 'yaml')!.children)
  expect(lines.map(({ children }) => children.map(textOf).join('')).join('\n')).toBe(text)
  expect(lines[2].children).toEqual([
    { type: 'element', tagName: 'span', properties: { className: ['hljs-string'] }, children: [{ type: 'text', value: '  key: value' }] },
  ])
})
