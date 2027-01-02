import type { ReactNode } from 'react'
import type { ChainedCommands, Editor } from '@tiptap/core'
import { closeHistory } from '@tiptap/pm/history'
import { NodeRange, type Node as EditorNode, type ResolvedPos } from '@tiptap/pm/model'
import { liftTarget } from '@tiptap/pm/transform'
import {
  CodeBlockIcon,
  ListBulletsIcon,
  ListChecksIcon,
  ListNumbersIcon,
  MinusIcon,
  QuotesIcon,
  TableIcon,
  TextHOneIcon,
  TextHThreeIcon,
  TextHTwoIcon,
  TextTIcon,
} from '@phosphor-icons/react'

export type BlockKind = {
  name: string
  icon: ReactNode
  /** What else it is found by. */
  keywords: string
  is: (node: EditorNode) => boolean
  /** Makes the blocks of the selection this kind, or puts a block of this kind there. */
  turn: (chain: ChainedCommands) => ChainedCommands
}

const isA = (type: string) => (node: EditorNode) => node.type.name === type

/** An item starts with plain text. One with a list in it stays an item in tiptap, so all of it leaves its list here. */
const outOfItems = (chain: ChainedCommands) =>
  chain.command(({ tr }) => {
    for (;;) {
      let item: NodeRange | undefined
      tr.doc.nodesBetween(tr.selection.from, tr.selection.to, (node, pos, parent, index) => {
        if (item || index || !node.isTextblock || !/Item$/.test(parent?.type.name ?? '')) return
        const $start = tr.doc.resolve(pos)
        item = new NodeRange($start, tr.doc.resolve($start.end()), $start.depth)
      })
      const target = item && liftTarget(item)
      if (!item || target == null) return true
      tr.lift(item, target)
    }
  })

const heading = (level: 1 | 2 | 3, icon: ReactNode): BlockKind => ({
  name: `Heading ${level}`,
  icon,
  keywords: `h${level} title`,
  is: (node) => node.type.name === 'heading' && node.attrs.level === level,
  turn: (chain) => outOfItems(chain).setHeading({ level }),
})

const text: BlockKind = {
  name: 'Text',
  icon: <TextTIcon />,
  keywords: 'paragraph',
  is: () => false,
  turn: (chain) => outOfItems(chain).clearNodes(),
}

/** Goes to an empty line for a block that holds no words of the line with the caret: that line, or a new one below. */
const toEmptyLine = (chain: ChainedCommands) =>
  chain.command(({ state, commands }) => {
    const { $to } = state.selection
    // Markdown has no list item that starts with such a block.
    if (!$to.parent.content.size) return !/Item$/.test($to.node(-1)?.type.name ?? '') || commands.clearNodes()
    const below = $to.after()
    return commands.insertContentAt(below, { type: 'paragraph' }) && commands.setTextSelection(below + 1)
  })

export const blockKinds: BlockKind[] = [
  text,
  heading(1, <TextHOneIcon />),
  heading(2, <TextHTwoIcon />),
  heading(3, <TextHThreeIcon />),
  { name: 'Bulleted list', icon: <ListBulletsIcon />, keywords: 'bullet ul', is: isA('bulletList'), turn: (chain) => chain.toggleBulletList() },
  { name: 'Numbered list', icon: <ListNumbersIcon />, keywords: 'ol', is: isA('orderedList'), turn: (chain) => chain.toggleOrderedList() },
  { name: 'To-do list', icon: <ListChecksIcon />, keywords: 'todo task checkbox', is: isA('taskList'), turn: (chain) => chain.toggleTaskList() },
  { name: 'Quote', icon: <QuotesIcon />, keywords: 'blockquote', is: isA('blockquote'), turn: (chain) => outOfItems(chain).clearNodes().setBlockquote() },
  {
    name: 'Code block',
    icon: <CodeBlockIcon />,
    keywords: '',
    is: isA('codeBlock'),
    // Code has no links and no bold, so words never become code: it starts below them.
    turn: (chain) => toEmptyLine(chain).setCodeBlock(),
  },
]

/** All that the menu of "/" and "+" puts in the text. */
export const blockChoices: BlockKind[] = [
  ...blockKinds,
  {
    name: 'Table',
    icon: <TableIcon />,
    keywords: '',
    is: () => false,
    turn: (chain) => toEmptyLine(chain).insertTable({ rows: 3, cols: 3, withHeaderRow: true }),
  },
  {
    name: 'Divider',
    icon: <MinusIcon />,
    keywords: 'line hr',
    is: () => false,
    // Above the empty line, where the caret stays. The command of tiptap selects a table that comes next.
    turn: (chain) =>
      toEmptyLine(chain)
        // On a line that is text already, tiptap would take it out of its list.
        .command(({ state, commands }) => state.selection.$from.parent.type.name === 'paragraph' || commands.setParagraph())
        .command(({ state, commands }) =>
          commands.insertContentAt(state.selection.$from.before(), { type: 'horizontalRule' }, { updateSelection: false }),
        ),
  },
]

/** Puts a block where the caret is, in place of what was typed to find it. */
export function putBlock(editor: Editor, kind: BlockKind, typed: { from: number; to: number }) {
  const same = kindAt(editor.state.selection.$from) === kind
  // One undo takes back only this.
  const chain = editor.chain().command(({ tr }) => !!closeHistory(tr)).deleteRange(typed)
  ;(same ? chain : kind.turn(chain)).scrollIntoView().run()
}

/** The kind of the innermost block that has one. */
export function kindAt($pos: ResolvedPos): BlockKind {
  for (let depth = $pos.depth; depth > 0; depth--) {
    const kind = blockKinds.find(({ is }) => is($pos.node(depth)))
    if (kind) return kind
  }
  return text
}
