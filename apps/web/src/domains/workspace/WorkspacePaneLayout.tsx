import { useEffect, useRef, type ReactNode } from 'react'
import { freshIds, leaves, type Layout, type Leaf, type Seen, type Tab } from './tree'
import type { Item } from '../../shared/model'
import { workspacePaneTabView } from './workspacePaneTabView'
import { createPanePlacer } from './workspacePanePlace'

export type PaneLayoutHost = {
  state: Layout
  set: (value: Layout | ((prev: Layout) => Layout)) => void
  compact: boolean
  perScreen: number
  active: Tab | undefined
  tabs: Tab[]
  folded: string[]
  hint: { id: string; edge: import('./tree').Edge } | null
  hintAt: (value: PaneLayoutHost['hint']) => void
  /** Panes that are new in the active tab, oldest first, and new tabs. None on load. */
  freshPanes: string[]
  freshTabs: string[]
  draggingTab: React.MutableRefObject<string | null>
  strip: React.RefObject<HTMLDivElement | null>
  menuKey: (e: React.KeyboardEvent<HTMLElement>) => void
  present: (e: React.MouseEvent<HTMLElement>, choices: import('./tree').Choice[]) => void
  over: (e: import('react').DragEvent, id?: string, edge?: import('./tree').Edge) => void
  dropTab: (e: import('react').DragEvent, target?: Tab, after?: boolean) => void
  dropPane: (e: import('react').DragEvent, t: Tab, p: Leaf) => void
  afterMidpoint: (e: import('react').DragEvent) => boolean
  actions: (e: React.MouseEvent<HTMLElement>, t: Tab) => void
  rename: (group: string, name?: string | undefined) => void
  renameTab: (t: Tab) => void
  tabName: (t: Tab) => string
  icon: (i: Item) => ReactNode
  label: (i: Item) => string
  agents: import('../../shared/model').Agent[]
  browseFiles: () => void
  renderItem: (
    item: Item,
    key: string,
    previewPlan: (path: string) => void,
    threadCreated: (thread: string) => void,
  ) => ReactNode
}

function useFresh(place: string | undefined, ids: string[]) {
  const seen = useRef<Seen | null>(null)
  const fresh = freshIds(seen.current, place, ids)
  useEffect(() => {
    seen.current = { place, ids, fresh }
  })
  return fresh
}

export function useWorkspacePaneLayout(given: Omit<PaneLayoutHost, 'freshPanes' | 'freshTabs'>) {
  const { active, tabs } = given
  const host: PaneLayoutHost = {
    ...given,
    freshPanes: useFresh(active?.id, active ? leaves(active.root).map((p) => p.id) : []),
    freshTabs: useFresh('strip', tabs.map((t) => t.id)),
  }
  const stageRef = useRef<HTMLDivElement>(null)
  const stage: ReactNode[] = []
  const tabView = workspacePaneTabView({ ...host, active: host.active })
  const { layoutPanes: runLayout } = createPanePlacer(host, stageRef, stage)
  function layoutPanes() {
    runLayout(host.active, host.compact)
  }
  return { stageRef, stage, tabView, layoutPanes }
}