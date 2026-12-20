import type { MouseEvent as ReactMouseEvent, ReactNode } from 'react'
import { MagnifyingGlassIcon } from '@phosphor-icons/react'
import type { Item } from '../../shared/model'
import {
  type Tab,
  type Choice,
  type Layout,
  sameItem,
  leaves,
  select,
  remove,
  insert,
  open,
} from './tree'

export function useWorkspaceTabMenus({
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
}: {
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
}) {
  function present(e: ReactMouseEvent<HTMLElement>, choices: Choice[]) {
    e.preventDefault()
    const r = e.currentTarget.getBoundingClientRect(),
      point = e.type === 'contextmenu' && !!e.clientX
    show({
      x: point ? e.clientX : r.left,
      y: point ? e.clientY : r.bottom + 5,
      choices,
      trigger: e.currentTarget.querySelector<HTMLElement>('[role=tab]') ?? e.currentTarget,
    })
  }

  function picker(e: ReactMouseEvent<HTMLElement>) {
    const choices: Choice[] = recent
      .filter((i) => items.some((x) => sameItem(i, x)))
      .map((i) => [
        <>
          {icon(i)}
          <span title={i.id}>{label(i)}</span>
        </>,
        () => set(open(state, i, 'new')),
      ])
    choices.push([
      <>
        <MagnifyingGlassIcon size={17} />
        <span className="pw-search-link">Search agents or files</span>
      </>,
      search,
    ])
    present(e, choices)
  }

  function groupTab(t: Tab, name?: string) {
    const group = name ?? window.prompt('Group name')?.trim()
    if (group === undefined || (!group && name !== '')) return
    const rest = tabs.filter((x) => x !== t)
    set(
      insert(
        { ...state, tabs: rest },
        { ...t, preview: false, group },
        group ? rest.filter((x) => x.group === group).pop() : undefined,
        true,
      ),
    )
  }

  function rename(group: string, name = window.prompt('Group name', group)?.trim()) {
    if (name === undefined || name === group || groups.includes(name)) return
    set({
      ...state,
      tabs: tabs.map((t) => (t.group === group ? { ...t, group: name } : t)),
      folded: folded.filter((g) => g !== group),
    })
  }

  function actions(e: ReactMouseEvent<HTMLElement>, t: Tab) {
    present(e, [
      ['a' in t.root ? 'Rename pane group' : 'Rename tab', () => renameTab(t)],
      ['New group…', () => groupTab(t)],
      ...groups.filter((g) => g !== t.group).map((g): Choice => [`Move to ${g}`, () => groupTab(t, g)]),
      ...(t.group ? [['Remove from group', () => groupTab(t, '')] as Choice] : []),
      ['Close other tabs', () => set(select({ ...state, tabs: [t] }, t))],
    ])
  }

  return { present, picker, groupTab, rename, actions }
}

export function makeTabName(label: (i: Item) => string, t: Tab) {
  if (t.title) return t.title
  const names = leaves(t.root).map((p) => label(p.item))
  return names.length <= 2 ? names.join(' + ') : `${names.slice(0, 2).join(', ')} +${names.length - 2}`
}

export function renameWorkspaceTab(
  state: Layout,
  set: (value: Layout) => void,
  label: (i: Item) => string,
  t: Tab,
) {
  const title = window.prompt('a' in t.root ? 'Group name' : 'Tab name', makeTabName(label, t))?.trim()
  if (title !== undefined) set(select(state, { ...t, title, preview: false }))
}
