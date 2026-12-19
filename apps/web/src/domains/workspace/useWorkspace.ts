import { useContext, useLayoutEffect, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { SpacePrefix, useStored, type Agent, type Doc, type Item } from '../../shared/model'
import { type Chat } from '../../shared/chats'
import { type Mode, type Edge, focused, current, open, restore } from './tree'
import { useWorkspacePaneLayout } from './WorkspacePaneLayout'
import { workspaceIcon, workspaceLabel } from './workspaceItemUi'
import { useWorkspaceDnD } from './useWorkspaceDnD'
import { useWorkspaceTabMenus } from './useWorkspaceTabMenus'
import { makeTabName, renameWorkspaceTab } from './useWorkspaceTabMenus.helpers'
import { workspaceItems } from './useWorkspaceItems'
import {
  useWorkspaceAgentPrune,
  useWorkspaceMenuPosition,
  useWorkspaceOpenRequest,
  useWorkspacePersistence,
  useWorkspaceTabScroll,
} from './useWorkspaceEffects'

type WorkspaceProps = {
  chats: Chat[]
  compact: boolean
  agents: Agent[]
  docs: Doc[]
  request: { item: Item; mode: Mode; seq: number } | null
  search: () => void
  browseFiles: () => void
  leftEdge: ReactNode
  rightEdge: ReactNode
  renderItem: (
    item: Item,
    key: string,
    header: (tools?: ReactNode) => ReactNode,
    previewPlan: (path: string) => void,
  ) => ReactNode
  onFocus: (item: Item | null) => void
}

export function useWorkspace(props: WorkspaceProps) {
  const { chats, compact, agents, docs, request, renderItem, search, onFocus } = props
  const items = workspaceItems(agents, docs)
  const prefix = useContext(SpacePrefix)
  const storage = prefix + 'polvo.workspace.v2'
  const [state, set] = useState(() => restore(items, storage, !prefix))
  useWorkspaceAgentPrune(agents, set)
  const [recent, setRecent] = useStored<Item[]>(
    'recent',
    prefix
      ? []
      : [items[0], items[agents.length], items[1], items[agents.length + 1], items[2]].filter(Boolean),
  )
  const [menu, show] = useState<{
    x: number
    y: number
    choices: import('./tree').Choice[]
    trigger: HTMLElement
  } | null>(null)
  const [hint, hintAt] = useState<{ id: string; edge: Edge } | null>(null)
  const popup = useRef<HTMLDivElement>(null),
    strip = useRef<HTMLDivElement>(null)
  const seq = useRef<number | undefined>(undefined),
    last = useRef('')
  const menuKey = workspaceMenuKey
  const { tabs, folded } = state
  const active = current(state)
  const focus = active && focused(active)
  const groups = [...new Set(tabs.map((t) => t.group).filter(Boolean))]
  const label = (i: Item) => workspaceLabel(agents, chats, i)
  const icon = (i: Item) => workspaceIcon(agents, i)
  const tabName = (t: import('./tree').Tab) => makeTabName(label, t)
  const renameTab = (t: import('./tree').Tab) => renameWorkspaceTab(state, set, label, t)

  useWorkspaceOpenRequest(request, seq, set, show)
  useWorkspacePersistence(state, focus, storage, onFocus, setRecent, last)
  useWorkspaceTabScroll(active?.id, tabs.length, folded, strip)
  useWorkspaceMenuPosition(menu, popup, show)

  const menus = useWorkspaceTabMenus({
    items,
    state,
    set,
    tabs,
    folded,
    groups,
    recent,
    search,
    show,
    icon,
    label,
    tabName,
    renameTab,
  })
  const dnd = useWorkspaceDnD({ items, chats, state, set, active, tabs, hintAt })
  const layout = useWorkspacePaneLayout({
    state,
    set,
    compact,
    active,
    tabs,
    folded,
    hint,
    hintAt,
    draggingTab: dnd.draggingTab,
    strip,
    menuKey,
    present: menus.present,
    over: dnd.over,
    dropTab: dnd.dropTab,
    dropPane: dnd.dropPane,
    afterMidpoint: dnd.afterMidpoint,
    actions: menus.actions,
    rename: menus.rename,
    renameTab,
    tabName,
    icon,
    label,
    renderItem,
  })
  layout.layoutPanes()

  const openItem = (item: Item, mode: Mode) => (s: typeof state) => open(s, item, mode)
  return {
    state, set, agents, active, tabs, focus, menu, show, hintAt, popup, strip,
    over: dnd.over, dropTab: dnd.dropTab, dragged: dnd.dragged, picker: menus.picker, actions: menus.actions,
    label, tabView: layout.tabView, stageRef: layout.stageRef, stage: layout.stage, openItem,
  }
}

function workspaceMenuKey(e: React.KeyboardEvent<HTMLElement>) {
  if (e.key !== 'ContextMenu' && !(e.shiftKey && e.key === 'F10')) return
  e.preventDefault()
  e.currentTarget.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))
}