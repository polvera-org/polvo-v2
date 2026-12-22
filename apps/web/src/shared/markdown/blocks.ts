import { closeHistory } from '@tiptap/pm/history'
import type { Node as EditorNode } from '@tiptap/pm/model'
import { NodeSelection, Selection, TextSelection, type EditorState, type Transaction } from '@tiptap/pm/state'

/* What can be done with a whole block of the document. A block is known by the position where it starts. */

export const isProperties = (node?: EditorNode | null) => node?.attrs.label === 'Properties'
const isEmptyLine = (node?: EditorNode | null) => node?.type.name === 'paragraph' && !node.childCount

/** The block that holds the whole selection. The properties are none: they stay as they are. */
export function blockAtCaret({ doc, selection }: EditorState): number | null {
  const { $from, $to } = selection
  if (!$from.depth) return selection instanceof NodeSelection ? $from.pos : null
  return $from.index(0) === $to.index(0) && !isProperties(doc.child($from.index(0))) ? $from.before(1) : null
}

/** Where a block has to go to stand before the block with number `index`. Null if that changes nothing. */
export function placeFor(doc: EditorNode, pos: number, index: number): number | null {
  if (isProperties(doc.nodeAt(pos))) return null
  // The properties stay first, and an empty line at the end stays last.
  const first = isProperties(doc.firstChild) ? 1 : 0
  const last = doc.childCount - (isEmptyLine(doc.lastChild) ? 1 : 0)
  const at = Math.max(first, Math.min(index, last))
  const own = doc.resolve(pos).index(0)
  return at === own || at === own + 1 ? null : doc.resolve(0).posAtIndex(at, 0)
}

/** The same for the place above the block before it, or below the one after it. */
export const nextTo = (doc: EditorNode, pos: number, step: -1 | 1) =>
  placeFor(doc, pos, doc.resolve(pos).index(0) + (step < 0 ? -1 : 2))

/** Puts the caret in a block at `to` as it was in the same block at `from`. A selected block would go with the next key. */
function moveCaret(tr: Transaction, selection: Selection, from: number, to: number) {
  const { anchor, head } = selection
  const end = to + tr.doc.nodeAt(to)!.nodeSize
  const [a, b] = [anchor - from + to, head - from + to]
  const inside = selection instanceof TextSelection && Math.min(a, b) > to && Math.max(a, b) < end
  return tr.setSelection(inside ? TextSelection.create(tr.doc, a, b) : Selection.near(tr.doc.resolve(to + 1)))
}

/** Moves the block itself, so it is saved as its original text. Each change here is one undo. */
export function moveBlock(tr: Transaction, pos: number, to: number) {
  const { selection } = tr
  const node = tr.doc.nodeAt(pos)!
  const at = to > pos ? to - node.nodeSize : to
  return moveCaret(closeHistory(tr).delete(pos, pos + node.nodeSize).insert(at, node), selection, pos, at)
}

export function duplicateBlock(tr: Transaction, pos: number) {
  const { selection } = tr
  const node = tr.doc.nodeAt(pos)!
  const below = pos + node.nodeSize
  return moveCaret(closeHistory(tr).insert(below, node), selection, pos, below)
}

export function deleteBlock(tr: Transaction, pos: number) {
  const end = pos + tr.doc.nodeAt(pos)!.nodeSize
  // A document has at least one block.
  if (tr.doc.childCount > 1) closeHistory(tr).delete(pos, end)
  else closeHistory(tr).replaceWith(pos, end, tr.doc.type.schema.nodes.paragraph.create())
  return tr.setSelection(Selection.near(tr.doc.resolve(pos)))
}

/** Puts the caret in an empty line below the block, or in the block if it is one. */
export function addBelow(tr: Transaction, pos: number) {
  const node = tr.doc.nodeAt(pos)!
  const below = isEmptyLine(node) ? pos : pos + node.nodeSize
  if (below !== pos) closeHistory(tr).insert(below, tr.doc.type.schema.nodes.paragraph.create())
  return tr.setSelection(TextSelection.create(tr.doc, below + 1))
}
