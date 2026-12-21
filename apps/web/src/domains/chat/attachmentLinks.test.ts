import { expect, test } from 'vitest'
import { splitAttachments, withAttachments } from './attachmentLinks'

const file = (name: string) => ({ v: 1, name, path: `/workspace/attachments/${name}` })

test.each([
  ['Look at these', ['a.png', 'b.pdf']],
  ['', ['a.png', 'b.pdf']],
  ['Two\n\nparagraphs', ['relatório-2.md']],
  ['No files', []],
])('the files of a message come back from its text: %j', (text, names) => {
  expect(splitAttachments(withAttachments(text, names.map(file)))).toEqual({ text, names })
})

test('a link inside the text stays there', () => {
  const text = '[a.png](/workspace/attachments/a.png) is wrong'
  expect(splitAttachments(text)).toEqual({ text, names: [] })
})
