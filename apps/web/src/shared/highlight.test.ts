import { expect, test } from 'vitest'
import { fileLanguage, largeTextLimit } from './codeText'
import { highlight, lowlight } from './highlight'

type Part = { type: string; value?: string; children?: Part[]; properties?: { className?: string[] } }
const textOf = (part: Part): string => part.value ?? (part.children ?? []).map(textOf).join('')

test.each([
  ['html', '<script>alert("a & b")</script>\r\n<p>&amp;</p>\r\n'],
  ['ts', 'const a = `<b>${x && y}</b>`\r\n// done\n'],
  ['yaml', 'name: "R&D"\r\ntools: [a, b]\r\n'],
  ['markdown', '---\r\nname: a\r\n---\r\n\r\n# A <script>\r\n\r\n- `x` & **y**\r\n'],
])('the colours of %s keep every character', (language, text) => {
  const tree = highlight(text, language)
  expect(tree?.children.some((part) => part.type === 'element')).toBe(true)
  expect(textOf(tree as Part)).toBe(text)
})

test.each(
  ['agent.yaml', 'a.ts', 'a.tsx', 'a.mjs', 'a.rs', 'a.py', 'a.json', 'a.sh', 'a.toml', 'a.md', 'a.plan']
    .concat(['a.go', 'a.sql', 'a.css', 'a.html', 'a.diff', 'Dockerfile', 'Makefile']),
)('the highlighter knows the language of %s', (name) => {
  expect(lowlight.registered(fileLanguage(name)!)).toBe(true)
})

test('the YAML at the top of a Markdown file is YAML, not a heading', () => {
  const parts = (highlight('---\ntags: [a]\n---\n\n# A\n', 'md') as Part).children!
  const texts = (name: string) =>
    parts.filter((part) => part.properties?.className?.includes(name)).map(textOf)
  expect(texts('hljs-attr')).toEqual(['tags:'])
  expect(texts('hljs-section')).toEqual(['# A'])
})

test('an unknown language and a very long text stay plain', () => {
  const long = (length: number) => 'a: 1\n'.repeat(length / 5)
  expect(highlight('a: 1', 'nonsense')).toBeNull()
  expect(highlight(long(largeTextLimit), 'yaml')).not.toBeNull()
  expect(highlight(long(largeTextLimit + 5), 'yaml')).toBeNull()
})

test('text that would freeze the page or lose a character stays plain', () => {
  expect(highlight('a'.repeat(100_000), 'ts')).toBeNull()
  // The highlighter adds a line break to this one.
  expect(highlight('a[', 'css')).toBeNull()
})
