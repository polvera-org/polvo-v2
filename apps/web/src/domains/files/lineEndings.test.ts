import { describe, expect, it } from 'vitest'
import { asSaved, asShown } from './lineEndings'

/** Changes the text as a text field shows it, and returns what goes to disk. */
const edit = (saved: string, change: (shown: string) => string) => asSaved(change(asShown(saved)), saved)

describe('asSaved', () => {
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

  it('gives a line its own ending back, also after another edit', () => {
    const saved = 'a\nb\r\nc\r\nd\r\ne\nf'
    expect(edit(saved, (shown) => 'X' + shown)).toBe('X' + saved)
    expect(edit(saved, (shown) => shown.replace('a', 'A').replace('f', 'F'))).toBe(saved.replace('a', 'A').replace('f', 'F'))
    expect(edit(saved, (shown) => shown.replace('a', 'a1\na2').replace('e\n', ''))).toBe('a1\r\na2\nb\r\nc\r\nd\r\nf')
    expect(edit(saved, (shown) => shown.replace('a\nb', 'ab'))).toBe('ab\r\nc\r\nd\r\ne\nf')
    expect(edit(saved, () => asShown(saved))).toBe(saved)
  })

  it('keeps every line break in a file that also uses a lone return', () => {
    const typed = 'p1\n\np2\nq\nr\n'
    expect(asShown(asSaved(typed, 'p1\rp2\nq\nr\n'))).toBe(typed)
  })

  it('keeps the byte order mark first, and does not show it', () => {
    expect(asShown('\uFEFFa\r\nb')).toBe('a\nb')
    expect(edit('\uFEFFa\nb\n', (shown) => 'X' + shown)).toBe('\uFEFFXa\nb\n')
    expect(edit('\uFEFFa\r\nb\n', (shown) => 'X' + shown)).toBe('\uFEFFXa\r\nb\n')
    expect(edit('\uFEFFa\r\nb\r\n', () => 'new')).toBe('\uFEFFnew')
  })

  it('remembers the ending of the file when everything was replaced', () => {
    expect(edit('a\r\nb\r\n', () => 'new\ntext\n')).toBe('new\r\ntext\r\n')
  })

  it('leaves the end of the file alone', () => {
    expect(edit('a\r\nb', (shown) => 'x' + shown)).toBe('xa\r\nb')
    expect(edit('a\r\nb\r\n\r\n', (shown) => 'x' + shown)).toBe('xa\r\nb\r\n\r\n')
  })
})
