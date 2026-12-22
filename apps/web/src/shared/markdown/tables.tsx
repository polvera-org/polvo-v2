import type { ReactNode } from 'react'
import { type Node, type Command, type Editor, type NodeConfig } from '@tiptap/core'
import { Table, TableCell, TableHeader, TableRow } from '@tiptap/extension-table'
import { DOMParser, Fragment, Slice, type Node as EditorNode, type Schema } from '@tiptap/pm/model'
import { Plugin, TextSelection } from '@tiptap/pm/state'
import { isInTable, selectedRect } from '@tiptap/pm/tables'
import { useEditorState } from '@tiptap/react'
import {
  ColumnsIcon,
  ColumnsPlusRightIcon,
  DotsThreeIcon,
  RowsIcon,
  RowsPlusBottomIcon,
  TextAlignCenterIcon,
  TextAlignLeftIcon,
  TextAlignRightIcon,
  TrashIcon,
} from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import { Menu } from '../../ui/Menu'
import { add, keepCaret, withBar, type BarProps } from './blockBar'

type Render = NonNullable<NodeConfig['renderMarkdown']>
type Align = 'left' | 'center' | 'right'

export const oneLine = (text: string) => text.replace(/\s*\n\s*/g, ' ').trim()

const renderTable: Render = (node, h) => {
  const row = (cells: string[]) => `| ${cells.join(' | ')} |`
  const [head, ...rows] = (node.content ?? []).map((line) =>
    row((line.content ?? []).map((cell) => oneLine(h.renderChildren(cell.content?.[0]?.content ?? [])).replaceAll('|', '\\|'))),
  )
  const signs: Record<string, string> = { left: ':--', center: ':-:', right: '--:' }
  const align = (node.content?.[0].content ?? []).map((cell) => signs[cell.attrs?.align] ?? '---')
  return [head, row(align), ...rows].join('\n')
}

/** Text of any kind for a cell, which holds one line, because Markdown cannot hold more. */
function inOneLine(content: Fragment, schema: Schema): Fragment {
  const line: EditorNode[] = []
  content.descendants((node) => {
    if (node.isTextblock && line.length) line.push(schema.text(' '))
    if (node.isText) line.push(schema.text(node.text!.replace(/\s*\n\s*/g, ' '), node.marks))
    else if (/Break$/.test(node.type.name)) line.push(schema.text(' '))
    else if (node.isInline) line.push(node)
    return !node.isInline
  })
  return Fragment.fromArray(line)
}

/** Puts the caret in the cell below, or in a paragraph below the table. */
const goBelow: Command = ({ state, tr }) => {
  if (!isInTable(state)) return false
  const { map, table, tableStart, left, bottom } = selectedRect(state)
  if (bottom < map.height) {
    const cell = map.map[bottom * map.width + left]
    tr.setSelection(TextSelection.create(tr.doc, tableStart + cell + table.nodeAt(cell)!.nodeSize - 2))
  } else {
    const end = tableStart + table.nodeSize - 1
    const next = tr.doc.resolve(end).nodeAfter
    if (next?.type.name !== 'paragraph' || next.childCount) tr.insert(end, state.schema.nodes.paragraph.create())
    tr.setSelection(TextSelection.create(tr.doc, end + 1))
  }
  tr.scrollIntoView()
  return true
}

export const addRow = (editor: Editor) => editor.chain().focus().addRowAfter().command(goBelow).run()
export const addColumn = (editor: Editor) => editor.chain().focus().addColumnAfter().goToNextCell().run()
export const alignColumn = (editor: Editor, align: Align) =>
  editor
    .chain()
    .focus()
    .command(({ state, tr }) => {
      const { map, tableStart, left, right } = selectedRect(state)
      // The cells below follow, see `keepShape`.
      for (let column = left; column < right; column++) tr.setNodeAttribute(tableStart + map.map[column], 'align', align)
      return true
    })
    .run()

const aligns: [string, Align, ReactNode][] = [
  ['Align left', 'left', <TextAlignLeftIcon />],
  ['Align centre', 'center', <TextAlignCenterIcon />],
  ['Align right', 'right', <TextAlignRightIcon />],
]

function TableBar({ editor, getPos }: BarProps) {
  const at = useEditorState({
    editor,
    selector: ({ editor: { state } }) => {
      if (!isInTable(state)) return null
      const { table, tableStart, map, top, left, right } = selectedRect(state)
      if (tableStart - 1 !== getPos()) return null
      return {
        header: top === 0,
        allColumns: right - left === map.width,
        align: table.firstChild!.child(left).attrs.align as Align | null,
      }
    },
  })
  const chain = () => editor.chain().focus()
  return (
    <>
      <Button variant="tool" title="Add row" aria-label="Add row" onMouseDown={keepCaret} onClick={() => addRow(editor)}>
        <RowsPlusBottomIcon />
      </Button>
      <Button variant="tool" title="Add column" aria-label="Add column" onMouseDown={keepCaret} onClick={() => addColumn(editor)}>
        <ColumnsPlusRightIcon />
      </Button>
      <Menu
        label="Table actions"
        title="Table actions"
        onMouseDown={keepCaret}
        items={[
          { name: 'Delete row', icon: <RowsIcon />, disabled: at?.header, run: () => chain().deleteRow().run() },
          { name: 'Delete column', icon: <ColumnsIcon />, disabled: at?.allColumns, run: () => chain().deleteColumn().run() },
          ...aligns.map(([name, align, icon]) => ({
            name,
            icon,
            pressed: at?.align === align,
            run: () => alignColumn(editor, align),
          })),
          { name: 'Delete table', icon: <TrashIcon />, run: () => chain().deleteTable().run() },
        ]}
      >
        <DotsThreeIcon weight="bold" />
      </Menu>
    </>
  )
}

const tableView = withBar(TableBar, (block) => {
  const scroller = add(block, 'div')
  scroller.className = 'tableWrapper'
  return add(add(scroller, 'table'), 'tbody')
})

/** The first row is the header, and every column is aligned like its header: Markdown has nothing else. */
const keepShape = new Plugin({
  appendTransaction: (changes, _, { doc, schema, tr }) => {
    if (!changes.some((change) => change.docChanged)) return null
    const { tableHeader, tableCell } = schema.nodes
    doc.descendants((table, pos) => {
      if (table.type.name !== 'table') return !table.isTextblock
      table.forEach((row, rowOffset, i) =>
        row.forEach((cell, cellOffset, column) => {
          const type = i ? tableCell : tableHeader
          const align = table.firstChild!.maybeChild(column)?.attrs.align ?? null
          if (cell.type !== type || cell.attrs.align !== align)
            tr.setNodeMarkup(pos + rowOffset + cellOffset + 2, type, { ...cell.attrs, align })
        }),
      )
      return false
    })
    return tr.docChanged ? tr : null
  },
  props: {
    // By its HTML, because the editor makes cells of all that is pasted into a table, over those beside it.
    handlePaste({ state, dispatch }, event, slice) {
      if (!isInTable(state) || /<t[dh][\s>]/i.test(event.clipboardData?.getData('text/html') ?? '')) return false
      dispatch(state.tr.replaceSelection(new Slice(inOneLine(slice.content, state.schema), 0, 0)).scrollIntoView())
      return true
    },
  },
})

/** What the header and the other cells have in common. */
const cell = (kind: typeof TableCell | typeof TableHeader, tag: string) =>
  (kind as typeof TableCell).extend({
    content: 'paragraph',
    // Markdown has no merged cells. The table engine fills the row of a pasted one.
    addAttributes() {
      const { colspan, rowspan, ...attributes } = this.parent!() as Record<string, object>
      return { ...attributes, colspan: { ...colspan, parseHTML: () => 1 }, rowspan: { ...rowspan, parseHTML: () => 1 } }
    },
    parseHTML: () => [
      {
        tag,
        getContent: (element, schema) => {
          const { content } = DOMParser.fromSchema(schema).parseSlice(element)
          return Fragment.from(schema.nodes.paragraph.create(null, inOneLine(content, schema)))
        },
      },
    ],
    addKeyboardShortcuts() {
      const inCell = () => isInTable(this.editor.state)
      return { Enter: () => this.editor.commands.command(goBelow), 'Shift-Enter': inCell, 'Mod-Enter': inCell }
    },
  })

export const tableExtensions: Node[] = [
  Table.extend({
    renderMarkdown: renderTable,
    addNodeView: () => tableView,
    addKeyboardShortcuts() {
      // The others delete a table when all its cells are selected. The text goes, the table stays.
      const { Tab, 'Shift-Tab': back } = this.parent!()
      return { Tab, 'Shift-Tab': back }
    },
    addProseMirrorPlugins() {
      return [keepShape, ...this.parent!()]
    },
  }),
  TableRow,
  cell(TableHeader, 'th'),
  cell(TableCell, 'td'),
]
