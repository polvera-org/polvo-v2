import type { EditorState } from '@tiptap/pm/state'
import { isInTable } from '@tiptap/pm/tables'

export type Sign = '/' | '[['
/** Where a sign stands with what is typed after it. */
export type Match = { from: number; to: number; query: string }

const patterns: Record<Sign, RegExp> = {
  // Not in a word or an address.
  '/': /(?<=^|\s)\/(\S*)$/,
  '[[': /\[\[([^[\]\n]*)$/,
}

/** The sign before the caret, if a block or a link can be put there. */
export function matchAt(state: EditorState, sign: Sign): Match | null {
  const { empty, $from } = state.selection
  const { parent, parentOffset, pos } = $from
  if (!empty || !parent.isTextblock || parent.type.spec.code || isInTable(state)) return null
  if ((state.storedMarks ?? $from.marks()).some(({ type }) => type.name === 'code')) return null
  const text = parent.textBetween(0, parentOffset, '', ({ type }) => (/Break$/.test(type.name) ? '\n' : '\uFFFC'))
  const match = patterns[sign].exec(text)
  return match && { from: pos - match[0].length, to: pos, query: match[1] }
}

/** The rows that fit, best first: the name starts with the words, a part of it or a keyword does, or holds them. */
export function bestFirst<T extends { label: string; keywords?: string }>(rows: T[], query: string): T[] {
  const words = query.trim().toLowerCase()
  const rank = ({ label, keywords = '' }: T) => {
    const text = `${label} ${keywords}`.toLowerCase()
    if (text.startsWith(words)) return 0
    if (text.split(/[\s/_-]+/).some((part) => part.startsWith(words))) return 1
    return text.includes(words) ? 2 : 3
  }
  return rows
    .map((row) => ({ row, rank: rank(row) }))
    .filter(({ rank }) => rank < 3)
    .sort((a, b) => a.rank - b.rank)
    .map(({ row }) => row)
}
