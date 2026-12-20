import type { DragEvent, ReactNode, RefObject } from 'react'
import { ColumnsIcon, DotsSixVerticalIcon, RowsIcon, XIcon } from '@phosphor-icons/react'
import {
  leaf,
  leaves,
  minPreviewPaneWidth,
  open,
  paneDrag,
  remove,
  select,
  setThread,
  split,
  tabDrag,
  type Leaf,
  type Tab,
} from './tree'
import { edgeAt } from './workspaceDrag'
import type { PaneLayoutHost } from './WorkspacePaneLayout'
import { Button } from '../../ui/Button'

export function pushWorkspacePaneLeaf({
  ctx,
  t,
  n,
  style,
  w,
  stageRef,
  stage,
}: {
  ctx: PaneLayoutHost
  t: Tab
  n: Leaf
  style: { left: string; top: string; width: string; height: string }
  w: number
  stageRef: RefObject<HTMLDivElement | null>
  stage: ReactNode[]
}) {
  const { state, set, compact, hint, draggingTab, over, dropPane, renderItem } = ctx
  const selected = t.focus === n.id
  const previewPlan = (path: string) => {
    const paneWidth = ((stageRef.current?.clientWidth ?? 0) * w) / 100
    const beside = !compact && paneWidth >= 2 * minPreviewPaneWidth
    set(
      open(
        select(state, { ...t, focus: n.id }),
        { kind: 'file', id: path },
        beside ? 'beside' : 'keep',
      ),
    )
  }
  const activate = () => {
    if (!selected) set(select(state, { ...t, focus: n.id }))
  }
  stage.push(
    <div
      key={n.id}
      style={style}
      className="pw-pane"
      data-active={selected}
      data-drop={hint?.id === n.id ? hint.edge : undefined}
      onChange={t.preview ? () => set(select(state, { ...t, preview: false })) : undefined}
      onSubmit={t.preview ? () => set(select(state, { ...t, preview: false })) : undefined}
      onPointerDownCapture={activate}
      onFocusCapture={activate}
      onDragOver={(e) => paneDragOver(e, t, n, draggingTab, over)}
      onDrop={(e) => dropPane(e, t, n)}
    >
      {renderItem(
        n.item,
        n.id,
        (tools) => (
          <PaneHandle ctx={ctx} t={t} n={n} tools={tools} />
        ),
        previewPlan,
        (thread) => set((prev) => setThread(prev, n.id, thread)),
      )}
    </div>,
  )
}

function paneDragOver(
  e: DragEvent,
  t: Tab,
  n: Leaf,
  draggingTab: PaneLayoutHost['draggingTab'],
  over: PaneLayoutHost['over'],
) {
  const edge = edgeAt(e)
  if (e.dataTransfer.types.includes(tabDrag)) {
    if (draggingTab.current === t.id) return
    over(e, n.id, edge === 'center' ? 'right' : edge)
  } else over(e, n.id, edge)
}

function PaneHandle({
  ctx,
  t,
  n,
  tools,
}: {
  ctx: PaneLayoutHost
  t: Tab
  n: Leaf
  tools?: ReactNode
}) {
  const { state, set, compact, label } = ctx
  return (
    <header
      className="pw-handle"
      draggable={'a' in t.root}
      onDragStart={(e) => e.dataTransfer.setData(paneDrag, n.id)}
    >
      {'a' in t.root && <DotsSixVerticalIcon size={15} aria-label="Drag pane" />}
      <span title={n.item.kind === 'file' ? n.item.id : label(n.item)}>{label(n.item)}</span>
      {tools}
      {compact && 'a' in t.root && (
        <Button
          aria-label="Next pane"
          onClick={() => {
            const list = leaves(t.root)
            set(select(state, { ...t, focus: list[(list.indexOf(n) + 1) % list.length].id }))
          }}
        >
          Next
        </Button>
      )}
      <Button
        title="Split right"
        aria-label="Split right"
        onClick={() => set(split(state, t, n, leaf(n.item, n.item.kind === 'chat'), 'right'))}
      >
        <ColumnsIcon size={15} />
      </Button>
      <Button
        title="Split down"
        aria-label="Split down"
        onClick={() => set(split(state, t, n, leaf(n.item, n.item.kind === 'chat'), 'bottom'))}
      >
        <RowsIcon size={15} />
      </Button>
      {'a' in t.root && (
        <Button aria-label="Close pane" title="Close pane" onClick={() => set(remove(state, t, n))}>
          <XIcon size={13} />
        </Button>
      )}
    </header>
  )
}