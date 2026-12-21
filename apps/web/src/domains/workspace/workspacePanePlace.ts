import type { ReactNode, RefObject } from 'react'
import { screens, type Tab, type Tree } from './tree'
import type { PaneLayoutHost } from './WorkspacePaneLayout'
import { pushWorkspacePaneDivider } from './WorkspacePaneDivider'
import { pushWorkspacePaneLeaf } from './WorkspacePaneLeaf'

export function createPanePlacer(
  ctx: PaneLayoutHost,
  stageRef: RefObject<HTMLDivElement | null>,
  stage: ReactNode[],
) {
  function place(t: Tab, n: Tree, x = 0, y = 0, w = 100, h = 100) {
    const style = { left: `${x}%`, top: `${y}%`, width: `${w}%`, height: `${h}%` }
    if ('item' in n) {
      pushWorkspacePaneLeaf({ ctx, t, n, style, w, stageRef, stage })
      return
    }
    const v = n.vertical,
      dx = v ? 0 : w * n.ratio,
      dy = v ? h * n.ratio : 0
    place(t, n.a, x, y, dx || w, dy || h)
    place(t, n.b, x + dx, y + dy, w - dx, h - dy)
    pushWorkspacePaneDivider({ ctx, t, n, style, x, y, w, h, dx, dy, stage })
  }

  function layoutPanes(active: Tab | undefined, compact: boolean) {
    stage.length = 0
    if (!active) return
    if (!compact) return place(active, active.root)
    const screen = screens(active, ctx.perScreen).find((panes) => panes.some((p) => p.id === active.focus))!
    screen.forEach((n, i) => place(active, n, 0, (i * 100) / screen.length, 100, 100 / screen.length))
  }

  return { layoutPanes }
}