import { describe, expect, it } from 'vitest'
import { keepLineEndings } from './lineEndings'

/** Changes the text as a text field shows it, and returns what goes to the draft. */
function edit(saved: string, change: (shown: string) => string, text = saved) {
  return keepLineEndings(change(text.replace(/\r\n?/g, '\n')), text, saved)
}

describe('keepLineEndings', () => {
  it('changes only the typed word', () => {
    for (const end of ['\n', '\r\n', '\r']) {
      const saved = ['a: 1', '\tb: 2  ', '', 'c: 3'].join(end)
      expect(edit(saved, (shown) => shown.replace('2', 'two'))).toBe(saved.replace('2', 'two'))
    }
  })

  it('gives a new line the ending the file uses most', () => {
    expect(edit('a\r\nb\r\n', (shown) => shown + 'c\n')).toBe('a\r\nb\r\nc\r\n')
    expect(edit('a\nb\n', (shown) => shown + 'c\n')).toBe('a\nb\nc\n')
    expect(edit('a\r\nb\r\nc\n', (shown) => shown + 'd\n')).toBe('a\r\nb\r\nc\nd\r\n')
    expect(edit('a\nb\nc\r\n', (shown) => shown + 'd\n')).toBe('a\nb\nc\r\nd\n')
    expect(edit('a', (shown) => shown + '\nb')).toBe('a\nb')
  })

  it('keeps the endings of lines nobody touched in a file that mixes them', () => {
    const saved = 'a\r\nb\nc\r\nd\n\r\ne'
    expect(edit(saved, (shown) => shown.replace('c', 'see'))).toBe('a\r\nb\nsee\r\nd\n\r\ne')
    expect(edit(saved, (shown) => shown.replace('c\n', ''))).toBe('a\r\nb\nd\n\r\ne')
  })

  it('gives the file back when the change is undone', () => {
    const saved = 'a\r\nb\nc\n'
    const draft = edit(saved, (shown) => shown.replace('\n', ''))
    expect(draft).toBe('ab\nc\n')
    expect(edit(saved, () => 'a\nb\nc\n', draft)).toBe(saved)
  })

  it('remembers the ending of the file when everything was deleted', () => {
    expect(edit('a\r\nb\r\n', () => 'new\ntext\n', '')).toBe('new\r\ntext\r\n')
  })

  it('leaves the end of the file alone', () => {
    expect(edit('a\r\nb', (shown) => 'x' + shown)).toBe('xa\r\nb')
    expect(edit('a\r\nb\r\n\r\n', (shown) => 'x' + shown)).toBe('xa\r\nb\r\n\r\n')
  })
})
