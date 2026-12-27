import { useContext, useRef, useState } from 'react'
import { SpacePrefix, useStored, type Item } from '../../shared/model'
import { type Mode, type Edge, focused, current, open, renameAgent, restore } from './tree'
import type { WorkspaceProps } from './Workspace'
import { useWorkspacePaneLayout } from './WorkspacePaneLayout'
import { workspaceIcon, workspaceLabel } from './workspaceItemUi'
import { useWorkspaceDnD } from './useWorkspaceDnD'
import { useWorkspaceTabMenus } from './useWorkspaceTabMenus'
import { makeTabName, renameWorkspaceTab } from './useWorkspaceTabMenus'
import { workspaceItems } from './useWorkspaceItems'
import {
  useWorkspaceAgentPrune,
  useWorkspaceMenuPosition,
  useWorkspaceOpenRequest,
  useWorkspacePersistence,
  useWorkspaceRenamedRecent,
  useWorkspaceTabScroll,
} from './useWorkspaceEffects'

export function useWorkspace(props: WorkspaceProps) {
  const { chats, compact, perScreen, agents, renamed, docs, request, renderItem, search, onFocus, tips, browseFiles } = props
  const items = workspaceItems(agents, docs)
  const prefix = useContext(SpacePrefix)
  const storage = prefix + 'polvo.workspace.v2'
  const [state, set] = useState(() => restore(items, storage))
  // Before the panes render, so that none loses its agent.
  const [followed, follow] = useState(renamed)
  if (followed !== renamed) {
    follow(renamed)
    for (const { from, to } of renamed) set((s) => renameAgent(s, from, to))
  }
  useWorkspaceAgentPrune(agents, set)
  const [recent, setRecent] = useStored<Item[]>('recent', [])
  useWorkspaceRenamedRecent(renamed, setRecent)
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

  useWorkspacePersistence(state, focus, storage, onFocus, setRecent, last)
  useWorkspaceTabScroll(active?.id, tabs.length, folded, strip)
  useWorkspaceMenuPosition(menu, popup, show)

  const menus = useWorkspaceTabMenus({
    items,
    state,
    set,
    active,
    tabs,
    folded,
    groups,
    recent,
    search,
    tips,
    show,
    icon,
    label,
    renameTab,
  })
  const dnd = useWorkspaceDnD({ items, chats, state, set, active, tabs, hintAt })
  const layout = useWorkspacePaneLayout({
    state,
    set,
    compact,
    perScreen,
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
    agents,
    browseFiles,
    renderItem,
  })
  layout.layoutPanes()
  useWorkspaceOpenRequest(request, seq, set, show, layout.stageRef, compact)

  const openItem = (item: Item, mode: Mode) => (s: typeof state) => open(s, item, mode)
  return {
    state, set, agents, active, tabs, focus, menu, show, hintAt, popup, strip,
    over: dnd.over, dropTab: dnd.dropTab, dragged: dnd.dragged, picker: menus.picker, more: menus.more,
    label, icon, tabView: layout.tabView, stageRef: layout.stageRef, stage: layout.stage, openItem,
  }
}

function workspaceMenuKey(e: React.KeyboardEvent<HTMLElement>) {
  if (e.key !== 'ContextMenu' && !(e.shiftKey && e.key === 'F10')) return
  e.preventDefault()
  e.currentTarget.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))
}
