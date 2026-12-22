import { expect, test } from 'vitest'
import { splitFrontmatter } from './frontmatter'

test.each([
  ['with a body', '---\nname: a\n---\n\n# A\n', 'name: a', '\n# A\n'],
  ['alone, with no last line break', '---\nname: a\n---', 'name: a', ''],
  ['with Windows line endings', '---\r\na: 1\r\nb: 2\r\n---\r\nText\r\n', 'a: 1\r\nb: 2', 'Text\r\n'],
  ['with a second line in the body', '---\na: 1\n---\nText\n\n---\n', 'a: 1', 'Text\n\n---\n'],
  ['after a byte order mark', '\uFEFF---\na: 1\n---\nText\n', 'a: 1', 'Text\n'],
  ['a rule at the top and another one later', '---\n\nText\n\n---\n', undefined, '---\n\nText\n\n---\n'],
  ['none', '# A\n', undefined, '# A\n'],
  ['a line at the top that never closes', '---\n\nText\n', undefined, '---\n\nText\n'],
  ['a longer line at the top', '----\na\n---\n', undefined, '----\na\n---\n'],
  ['not at the top', '\n---\na: 1\n---\n', undefined, '\n---\na: 1\n---\n'],
])('frontmatter: %s', (_name, text, yaml, body) => {
  const split = splitFrontmatter(text)
  expect(split.yaml).toBe(yaml)
  expect(split.body).toBe(body)
  expect(split.frontmatter + split.body).toBe(text)
})
