import type { Editor } from '@tiptap/core'
import { closeHistory } from '@tiptap/pm/history'

/** Splits the inside of `[[Note#Part|words]]`. Without words, the link shows its target. */
export function readNoteLink(inner: string): { name: string; href: string; words: string } {
  const [target, ...words] = inner.split('|')
  const [name, part] = target.split('#')
  return {
    name: name.trim(),
    href: encodeURIComponent(name.trim()) + (part?.trim() ? '#' + encodeURIComponent(part.trim()) : ''),
    words: words.join('|').trim() || target.trim(),
  }
}

/** Puts a note link in place of what was typed to find the note. */
export const putNoteLink = (editor: Editor, inner: string, { from, to }: { from: number; to: number }) =>
  editor
    .chain()
    .command(({ state, tr }) => {
      const link = state.schema.nodes.noteLink.create({ inner }, null, state.selection.$from.marks())
      // One undo takes back only this.
      return !!closeHistory(tr).replaceWith(from, to, link)
    })
    .scrollIntoView()
    .run()
