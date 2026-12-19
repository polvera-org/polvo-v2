import type { DragEvent } from 'react'
import type { Item } from '../../shared/model'
import {
  type Tab,
  type Tree,
  type Leaf,
  type Layout,
  leaf,
  leaves,
  remove,
  replace,
  select,
  split,
  tabDrag,
  paneDrag,
} from './tree'
import { edgeAt } from './workspaceDrag'

export function dropWorkspacePane(
  e: DragEvent,
  t: Tab,
  p: Leaf,
  state: Layout,
  set: (value: Layout) => void,
  tabs: Tab[],
  dragged: (e: DragEvent) => Item | undefined,
  hintAt: (value: null) => void,
) {
  e.preventDefault()
  e.stopPropagation()
  hintAt(null)
  const source = tabs.find((tab) => tab.id === e.dataTransfer.getData(tabDrag))
  if (source) {
    if (source.id === t.id) return
    const edge = edgeAt(e)
    set(
      split(
        remove(state, source),
        t,
        p,
        source.root,
        edge === 'center' ? 'right' : edge,
        source.focus,
      ),
    )
    return
  }
  const paneId = e.dataTransfer.getData(paneDrag)
  const from = leaves(t.root).find((x) => x.id === paneId)
  const item = dragged(e)
  const edge = edgeAt(e)
  if (from === p) return
  if (from && edge === 'center') {
    const swap = (n: Tree): Tree =>
      'item' in n ? (n === from ? p : n === p ? from : n) : { ...n, a: swap(n.a), b: swap(n.b) }
    set(select(state, { ...t, root: swap(t.root), focus: from.id }))
  } else if (from || item) {
    const base = from ? { ...t, root: replace(t.root, from.id, null)! } : t
    set(split(state, base, p, from ?? leaf(item!), edge))
  }
}