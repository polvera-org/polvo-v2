import { useRef, type Dispatch, type SetStateAction } from 'react'
import type { DragEvent } from 'react'
import type { Item } from '../../shared/model'
import type { Chat } from '../../shared/chats'
import {
  type Tab,
  type Edge,
  type Leaf,
  type Layout,
  sameItem,
  external,
  paneDrag,
  tabDrag,
  leaf,
  tabFor,
  leaves,
  focused,
  remove,
  insert,
  split,
} from './tree'
import { dropWorkspacePane } from './workspaceDropPane'

export function useWorkspaceDnD({
  items,
  chats,
  state,
  set,
  active,
  tabs,
  hintAt,
}: {
  items: Item[]
  chats: Chat[]
  state: Layout
  set: (value: Layout | ((prev: Layout) => Layout)) => void
  active: Tab | undefined
  tabs: Tab[]
  hintAt: Dispatch<SetStateAction<{ id: string; edge: Edge } | null>>
}) {
  const draggingTab = useRef<string | null>(null)

  function dragged(e: DragEvent) {
    try {
      const i: Item = JSON.parse(e.dataTransfer.getData(external))
      const match = items.find((x) => sameItem(x, i))
      if (
        match?.kind === 'chat' &&
        i.thread &&
        chats.some((c) => c.agent === i.id && c.thread === i.thread)
      )
        return { ...match, thread: i.thread }
      return match
    } catch {
      return undefined
    }
  }

  function over(e: DragEvent, id = '', edge: Edge = 'center') {
    if (
      !e.dataTransfer.types.some(
        (type) => type === external || type === paneDrag || (edge !== 'center' && type === tabDrag),
      )
    )
      return
    e.preventDefault()
    e.stopPropagation()
    hintAt((prev) => (prev?.id === id && prev.edge === edge ? prev : { id, edge }))
  }

  function afterMidpoint(e: DragEvent) {
    const r = e.currentTarget.getBoundingClientRect()
    return e.clientX > r.left + r.width / 2
  }

  function dropTab(e: DragEvent, target?: Tab, after = false) {
    e.preventDefault()
    e.stopPropagation()
    hintAt(null)
    const tabId = e.dataTransfer.getData(tabDrag)
    const source = tabs.find((t) => t.id === tabId)
    if (source && source === target) return
    const paneId = e.dataTransfer.getData(paneDrag)
    const moving = active && leaves(active.root).find((p) => p.id === paneId)
    const item = dragged(e)
    const tab = source ?? (moving || item ? tabFor(moving ?? leaf(item!)) : null)
    if (!tab) return
    const rest = source ? remove(state, source) : moving ? remove(state, active!, moving) : state
    if (moving && target && target !== active) {
      set(split(rest, target, focused(target), moving, 'right'))
      return
    }
    set(
      insert(
        rest,
        { ...tab, preview: false, group: target?.group || '' },
        rest.tabs.find((t) => t.id === target?.id),
        after,
      ),
    )
  }

  function dropPane(e: DragEvent, t: Tab, p: Leaf) {
    dropWorkspacePane(e, t, p, state, set, tabs, dragged, hintAt)
  }

  return { draggingTab, dragged, over, afterMidpoint, dropTab, dropPane }
}