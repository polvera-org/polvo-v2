import type { ReactNode } from 'react'
import type { Tab, Tree } from './tree'

export function GroupGlyph({ tab }: { tab: Tab }) {
  function draw(node: Tree, x: number, y: number, w: number, h: number): ReactNode {
    if ('item' in node)
      return (
        <rect
          x={x + 1}
          y={y + 1}
          width={Math.max(1, w - 2)}
          height={Math.max(1, h - 2)}
          rx={1.2}
          stroke="currentColor"
          strokeWidth={1.2}
          fill={tab.focus === node.id ? 'currentColor' : 'none'}
        />
      )
    const dx = node.vertical ? 0 : w * node.ratio,
      dy = node.vertical ? h * node.ratio : 0
    return (
      <>
        {draw(node.a, x, y, dx || w, dy || h)}
        {draw(node.b, x + dx, y + dy, w - dx, h - dy)}
      </>
    )
  }
  return (
    <svg aria-hidden="true" className="pw-glyph" viewBox="0 0 24 18" width={22} height={17}>
      {draw(tab.root, 0, 0, 24, 18)}
    </svg>
  )
}