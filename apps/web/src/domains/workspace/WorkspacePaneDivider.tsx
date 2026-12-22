import type { ReactNode } from 'react'
import { clamp, replace, select, type Tab, type Tree } from './tree'
import type { PaneLayoutHost } from './WorkspacePaneLayout'

export function pushWorkspacePaneDivider({
  ctx,
  t,
  n,
  style,
  x,
  y,
  w,
  h,
  dx,
  dy,
  stage,
}: {
  ctx: PaneLayoutHost
  t: Tab
  n: Extract<Tree, { vertical: boolean }>
  style: { left: string; top: string; width: string; height: string }
  x: number
  y: number
  w: number
  h: number
  dx: number
  dy: number
  stage: ReactNode[]
}) {
  const { state, set } = ctx
  const v = n.vertical
  const resize = (ratio: number) =>
    set(select(state, { ...t, root: replace(t.root, n.id, { ...n, ratio: clamp(ratio) })! }))
  stage.push(
    <div
      key={n.id}
      className="pw-divider"
      role="separator"
      aria-label="Resize panes"
      tabIndex={0}
      aria-orientation={v ? 'horizontal' : 'vertical'}
      aria-valuenow={Math.round(n.ratio * 100)}
      aria-valuemin={15}
      aria-valuemax={85}
      style={{
        ...style,
        left: `${x + dx}%`,
        top: `${y + dy}%`,
        ...(v ? { height: 7 } : { width: 7 }),
      }}
      onDoubleClick={() => resize(0.5)}
      onPointerDown={(e) => {
        e.preventDefault()
        e.currentTarget.setPointerCapture(e.pointerId)
        e.currentTarget.parentElement!.dataset.resizing = ''
      }}
      onLostPointerCapture={(e) => delete e.currentTarget.parentElement!.dataset.resizing}
      onPointerMove={(e) => {
        if (!e.currentTarget.hasPointerCapture(e.pointerId)) return
        const r = e.currentTarget.parentElement!.getBoundingClientRect()
        resize(
          v
            ? (((e.clientY - r.top) * 100) / r.height - y) / h
            : (((e.clientX - r.left) * 100) / r.width - x) / w,
        )
      }}
      onKeyDown={(e) => {
        if (e.key === (v ? 'ArrowUp' : 'ArrowLeft')) resize(n.ratio - 0.05)
        if (e.key === (v ? 'ArrowDown' : 'ArrowRight')) resize(n.ratio + 0.05)
      }}
    />,
  )
}