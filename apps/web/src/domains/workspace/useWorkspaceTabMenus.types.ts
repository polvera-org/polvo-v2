import type { MouseEvent as ReactMouseEvent, ReactNode } from 'react'
import type { Item } from '../../shared/model'
import type { Choice, Layout, Tab } from './tree'

export type UseWorkspaceTabMenusArgs = {
  items: Item[]
  state: Layout
  set: (value: Layout | ((prev: Layout) => Layout)) => void
  tabs: Tab[]
  folded: string[]
  groups: string[]
  recent: Item[]
  search: () => void
  show: (value: {
    x: number
    y: number
    choices: Choice[]
    trigger: HTMLElement
  } | null) => void
  icon: (i: Item) => ReactNode
  label: (i: Item) => string
  tabName: (t: Tab) => string
  renameTab: (t: Tab) => void
}

export type TabMenuPresent = (e: ReactMouseEvent<HTMLElement>, choices: Choice[]) => void