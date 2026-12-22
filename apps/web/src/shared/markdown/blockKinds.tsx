import type { ReactNode } from 'react'
import type { ChainedCommands } from '@tiptap/core'
import type { Node as EditorNode, ResolvedPos } from '@tiptap/pm/model'
import {
  CodeBlockIcon,
  ListBulletsIcon,
  ListChecksIcon,
  ListNumbersIcon,
  QuotesIcon,
  TextHOneIcon,
  TextHThreeIcon,
  TextHTwoIcon,
  TextTIcon,
} from '@phosphor-icons/react'

export type BlockKind = {
  name: string
  icon: ReactNode
  is: (node: EditorNode) => boolean
  /** Makes the blocks of the selection this kind. */
  turn: (chain: ChainedCommands) => ChainedCommands
}

const isA = (type: string) => (node: EditorNode) => node.type.name === type

const heading = (level: 1 | 2 | 3, icon: ReactNode): BlockKind => ({
  name: `Heading ${level}`,
  icon,
  is: (node) => node.type.name === 'heading' && node.attrs.level === level,
  turn: (chain) => chain.setHeading({ level }),
})

const text: BlockKind = { name: 'Text', icon: <TextTIcon />, is: () => false, turn: (chain) => chain.clearNodes() }

export const blockKinds: BlockKind[] = [
  text,
  heading(1, <TextHOneIcon />),
  heading(2, <TextHTwoIcon />),
  heading(3, <TextHThreeIcon />),
  { name: 'Bulleted list', icon: <ListBulletsIcon />, is: isA('bulletList'), turn: (chain) => chain.toggleBulletList() },
  { name: 'Numbered list', icon: <ListNumbersIcon />, is: isA('orderedList'), turn: (chain) => chain.toggleOrderedList() },
  { name: 'To-do list', icon: <ListChecksIcon />, is: isA('taskList'), turn: (chain) => chain.toggleTaskList() },
  { name: 'Quote', icon: <QuotesIcon />, is: isA('blockquote'), turn: (chain) => chain.clearNodes().setBlockquote() },
  {
    name: 'Code block',
    icon: <CodeBlockIcon />,
    is: isA('codeBlock'),
    // Code has no links and no bold, so words never become code: it starts below them.
    turn: (chain) =>
      chain.command(({ state, commands }) => {
        const { $to } = state.selection
        if (!$to.parent.content.size) return commands.setCodeBlock()
        const below = $to.after()
        return commands.insertContentAt(below, { type: 'codeBlock' }) && commands.setTextSelection(below + 1)
      }),
  },
]

/** The kind of the innermost block that has one. */
export function kindAt($pos: ResolvedPos): BlockKind {
  for (let depth = $pos.depth; depth > 0; depth--) {
    const kind = blockKinds.find(({ is }) => is($pos.node(depth)))
    if (kind) return kind
  }
  return text
}
