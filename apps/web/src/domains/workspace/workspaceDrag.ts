import type { DragEvent } from 'react'
import type { Edge } from './tree'

export function edgeAt(e: DragEvent): Edge {
  const r = e.currentTarget.getBoundingClientRect()
  const x = (e.clientX - r.left) / r.width,
    y = (e.clientY - r.top) / r.height
  const min = Math.min(x, 1 - x, y, 1 - y)
  return min > 0.25
    ? 'center'
    : min === x
      ? 'left'
      : min === y
        ? 'top'
        : min === 1 - x
          ? 'right'
          : 'bottom'
}