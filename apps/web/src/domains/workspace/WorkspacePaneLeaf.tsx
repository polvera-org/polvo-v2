import type { DragEvent, ReactNode, RefObject } from 'react'
import { DotsSixVerticalIcon, XIcon } from '@phosphor-icons/react'
import {
  fill,
  minPreviewPaneWidth,
  open,
  paneDrag,
  remove,
  select,
  setThread,
  tabDrag,
  type Leaf,
  type Tab,
} from './tree'
import { edgeAt } from './workspaceDrag'
import type { PaneLayoutHost } from './WorkspacePaneLayout'
import { Button } from '../../ui/Button'
import { EmptyWorkspace } from './WorkspaceEmpty'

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
  const { state, set, compact, hint, draggingTab, over, dropPane, renderItem, agents, browseFiles } = ctx
  const selected = t.focus === n.id
  const previewPlan = (path: string) => {
    const paneWidth = ((stageRef.current?.clientWidth ?? 0) * w) / 100
    const beside = !compact && paneWidth >= 2 * minPreviewPaneWidth
    set(
      open(
        select(state, { ...t, focus: n.id }),
        { kind: 'file', id: path },
        beside ? 'beside' : 'open',
      ),
    )
  }
  const activate = () => {
    if (!selected) set(select(state, { ...t, focus: n.id }))
  }
  // A new pane lies under the ones before it: the pane that makes room uncovers it.
  const age = ctx.freshPanes.indexOf(n.id)
  stage.push(
    <div
      key={n.id}
      style={{ ...style, zIndex: -1 - age }}
      className="pw-pane"
      data-active={selected}
      data-drop={hint?.id === n.id ? hint.edge : undefined}
      onPointerDownCapture={activate}
      onFocusCapture={activate}
      onDragOver={(e) => paneDragOver(e, t, n, draggingTab, over)}
      onDrop={(e) => dropPane(e, t, n)}
    >
      <div className="pw-head">{'a' in t.root && <PaneHandle ctx={ctx} t={t} n={n} />}</div>
      {n.item.kind === 'pick' ? (
        <EmptyWorkspace
          agents={agents}
          browseFiles={browseFiles}
          openChat={(id) => set((prev) => fill(prev, n.id, { kind: 'chat', id }))}
        />
      ) : (
        renderItem(n.item, n.id, previewPlan, (thread) => set((prev) => setThread(prev, n.id, thread)))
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

function PaneHandle({ ctx, t, n }: { ctx: PaneLayoutHost; t: Tab; n: Leaf }) {
  const { state, set, label } = ctx
  return (
    <header
      className="pw-handle"
      draggable
      onDragStart={(e) => e.dataTransfer.setData(paneDrag, n.id)}
    >
      <DotsSixVerticalIcon size={15} aria-hidden />
      <span title={n.item.kind === 'file' ? n.item.id : label(n.item)}>{label(n.item)}</span>
      <Button aria-label="Close pane" title="Close pane" onClick={() => set(remove(state, t, n))}>
        <XIcon size={13} />
      </Button>
    </header>
  )
}
