import type { ReactNode } from 'react'
import type { Item } from '../../shared/model'

export type Mode = 'open' | 'split' | 'new'
export const maxPanes = 8
/**
 * The smallest pane that an automatic split makes, in CSS pixels. As wide as the narrowest phone, and high
 * enough for the pane's header, a chat's message box and some lines above it. A split by hand has no floor.
 */
export const smallestSplit = { width: 320, height: 240 }
export type Leaf = { id: string; item: Item }
export type Branch = { id: string; vertical: boolean; ratio: number; a: Tree; b: Tree }
export type Tree = Leaf | Branch
/** `newest` is the pane that the app last opened beside another. */
export type Tab = { id: string; root: Tree; focus: string; group: string; title: string; newest?: string }
export type Layout = { tabs: Tab[]; active: string; folded: string[] }
export type Edge = 'left' | 'right' | 'top' | 'bottom' | 'center'
export type Choice = [ReactNode, () => void]
export const sameItem = (a: Item, b: Item) => a.kind === b.kind && a.id === b.id
export const external = 'application/x-polvo-item',
  paneDrag = 'application/x-polvo-pane',
  tabDrag = 'application/x-polvo-tab'
export const uid = () => crypto.randomUUID?.() ?? crypto.getRandomValues(new Uint32Array(4)).join('-')
/** Marks a chat whose thread the server has not created yet. */
export const unsavedThread = 'new-'
/** What a new split shows until the user picks an agent or a file for it. */
export const pick: Item = { kind: 'pick', id: '' }
export const leaf = (item: Item, fresh = false): Leaf => {
  const id = uid()
  return { id, item: fresh && item.kind === 'chat' ? { ...item, thread: unsavedThread + id } : item }
}
export const tabFor = (root: Leaf): Tab => ({ id: uid(), root, focus: root.id, group: '', title: '' })
export const leaves = (n: Tree): Leaf[] => ('item' in n ? [n] : [...leaves(n.a), ...leaves(n.b)])
export type Seen = { place: string | undefined; ids: string[]; fresh: string[] }
/** The ids that appeared while the same place stayed open, oldest first: only these move in. */
export const freshIds = (before: Seen | null, place: string | undefined, ids: string[]): string[] =>
  before && before.place === place
    ? [...before.fresh.filter((id) => ids.includes(id)), ...ids.filter((id) => !before.ids.includes(id))]
    : []
/** A tab's panes as a phone shows them: in reading order, `size` on a screen. */
export const screens = (t: Tab, size: number): Leaf[][] =>
  leaves(t.root).flatMap((_, i, all) => (i % size ? [] : [all.slice(i, i + size)]))
export const focused = (t: Tab) => leaves(t.root).find((p) => p.id === t.focus)!
export const current = (s: Layout) => s.tabs.find((t) => t.id === s.active)
export const clamp = (v: number) => Math.min(0.85, Math.max(0.15, v))
export function replace(n: Tree, id: string, value: Tree | null): Tree | null {
  if (n.id === id) return value
  if ('item' in n) return n
  const a = replace(n.a, id, value),
    b = replace(n.b, id, value)
  return a && b ? { ...n, a, b } : a || b
}
/** Shows another item in a pane. */
export function fill(s: Layout, paneId: string, item: Item): Layout {
  return {
    ...s,
    tabs: s.tabs.map((t) =>
      leaves(t.root).some((p) => p.id === paneId)
        ? { ...t, root: replace(t.root, paneId, { id: paneId, item })! }
        : t,
    ),
  }
}
/** Points a pane at the thread the server created for its new chat. */
export function setThread(s: Layout, paneId: string, thread: string): Layout {
  const pane = s.tabs.flatMap((t) => leaves(t.root)).find((p) => p.id === paneId)
  if (!pane) return s
  const { kind, id } = pane.item
  return fill(s, paneId, { kind, id, thread })
}
export function select(s: Layout, tab: Tab): Layout {
  return {
    active: tab.id,
    tabs: s.tabs.map((t) => (t.id === tab.id ? tab : t)),
    folded: s.folded.includes(tab.group) ? s.folded.filter((g) => g !== tab.group) : s.folded,
  }
}
export function remove(s: Layout, tab: Tab, pane?: Leaf): Layout {
  const root = pane && replace(tab.root, pane.id, null)
  if (root) {
    const rest = leaves(root)
    const at = leaves(tab.root).findIndex((p) => p.id === pane.id)
    return select(s, {
      ...tab,
      root,
      title: 'item' in root ? '' : tab.title,
      focus: pane.id === tab.focus ? rest[Math.min(at, rest.length - 1)].id : tab.focus,
    })
  }
  const tabs = s.tabs.filter((t) => t !== tab)
  const next = tabs[Math.min(s.tabs.indexOf(tab), tabs.length - 1)]
  return tab.id !== s.active
    ? { ...s, tabs }
    : next
      ? select({ ...s, tabs }, next)
      : { tabs, active: '', folded: [] }
}
export function insert(s: Layout, tab: Tab, target?: Tab, after = false) {
  const tabs = [...s.tabs]
  tabs.splice(target ? tabs.indexOf(target) + Number(after) : tabs.length, 0, tab)
  return select({ ...s, tabs }, tab)
}
export function split(
  s: Layout,
  tab: Tab,
  target: Leaf,
  incoming: Tree,
  edge: Edge,
  incomingFocus = leaves(incoming)[0].id,
): Layout {
  const first = edge === 'left' || edge === 'top'
  const branch = {
    id: uid(),
    vertical: edge === 'top' || edge === 'bottom',
    ratio: 0.5,
    a: first ? incoming : target,
    b: first ? target : incoming,
  }
  return select(s, {
    ...tab,
    root: replace(tab.root, target.id, branch)!,
    focus: incomingFocus,
  })
}
/** Moves a tab's panes beside the focused pane of the tab before it. */
export function join(s: Layout, tab: Tab): Layout {
  const previous = s.tabs[s.tabs.indexOf(tab) - 1]
  return remove(split(s, previous, focused(previous), tab.root, 'right', tab.focus), tab)
}
type Size = { clientWidth: number; clientHeight: number }
const parent = (n: Tree, id: string): Branch | undefined =>
  'item' in n ? undefined : n.a.id === id || n.b.id === id ? n : (parent(n.a, id) ?? parent(n.b, id))
/** The width and height of a pane, on a stage of this size. */
function sizeOf(n: Tree, id: string, width: number, height: number): [number, number] | undefined {
  if (n.id === id) return [width, height]
  if ('item' in n) return
  const [w, h] = n.vertical ? [width, height * n.ratio] : [width * n.ratio, height]
  return sizeOf(n.a, id, w, h) ?? sizeOf(n.b, id, n.vertical ? width : width - w, n.vertical ? height - h : height)
}
/**
 * Opens a pane beside the newest one that was opened this way, or else beside the focused one.
 * The turn goes right, then down, then right, and starts again with right in a tab of one pane.
 * When the newest pane is gone and several are left, the longer side of the focused one is split.
 * A tab of several panes makes no pane when the two halves would be under `smallestSplit`.
 */
function beside(s: Layout, tab: Tab, item: Item, stage?: Size | null): Layout | undefined {
  const newest = leaves(tab.root).find((p) => p.id === tab.newest)
  const target = newest ?? focused(tab)
  // A stage that is not laid out has no size to go by.
  const size = stage?.clientWidth ? sizeOf(tab.root, target.id, stage.clientWidth, stage.clientHeight) : undefined
  const down = newest
    ? parent(tab.root, newest.id)?.vertical === false
    : !('item' in tab.root) && !!tab.newest && !!size && size[0] <= size[1]
  // One pane always splits: in a small window too, a file opened from a chat must show beside the chat.
  const [across, along] = down ? [1, 2] : [2, 1]
  if (size && !('item' in tab.root) && (size[0] / across < smallestSplit.width || size[1] / along < smallestSplit.height))
    return
  const next = leaf(item)
  return split(s, { ...tab, newest: next.id }, target, next, down ? 'bottom' : 'right')
}
/**
 * Where no pane can be made, the newest one that the app opened shows the item instead. Not a pane split by
 * hand, and not the chat that asked, which is the focused one. Nothing typed is lost: unsent messages and
 * unsaved files are kept as drafts. The place gets a new pane id, so that nothing meant for the old one, such
 * as the thread of its new chat, reaches the item.
 */
function reuse(s: Layout, tab: Tab, item: Item): Layout | undefined {
  const newest = leaves(tab.root).find((p) => p.id === tab.newest)
  if (!newest || (newest.id === tab.focus && newest.item.kind === 'chat')) return
  const next = leaf(item)
  return select(s, { ...tab, root: replace(tab.root, newest.id, next)!, focus: next.id, newest: next.id })
}
/** A phone shows panes two on a screen, so there a split goes right of the focused pane. */
export function open(s: Layout, item: Item, mode: Mode, stage?: Size | null, phone = false): Layout {
  const active = current(s)
  const target = active && focused(active)
  if (target?.item.kind === 'pick' && mode !== 'new') return fill(s, target.id, item)
  // A file beside another is there once: a link that is clicked again only shows it.
  const shown = mode === 'split' && item.kind === 'file' && active && leaves(active.root).find((p) => sameItem(p.item, item))
  if (shown) return select(s, { ...active, focus: shown.id })
  if (mode === 'split' && active && leaves(active.root).length < maxPanes) {
    const next = phone ? split(s, active, focused(active), leaf(item), 'right') : beside(s, active, item, stage)
    if (next) return next
  }
  // Also where there is no room to split: an item that already has a tab or a pane is shown.
  if (mode !== 'new') {
    for (const tab of [active, ...s.tabs]) {
      if (!tab) continue
      const hit = [focused(tab), ...leaves(tab.root)].find(
        (p) => sameItem(p.item, item) && (p.item.thread ?? 'main') === (item.thread ?? 'main'),
      )
      if (hit) return select(s, { ...tab, focus: hit.id })
    }
  }
  return (mode === 'split' && active && reuse(s, active, item)) || insert(s, tabFor(leaf(item, mode === 'new')))
}
/** An agent has another id: its chats and the files in its folder follow. */
export function renameItem(item: Item, from: string, to: string): Item {
  const folder = `agents/${from}/`
  if (item.kind === 'chat') return item.id === from ? { ...item, id: to } : item
  return item.kind === 'file' && item.id.startsWith(folder)
    ? { ...item, id: `agents/${to}/${item.id.slice(folder.length)}` }
    : item
}
/** `renameItem` in every pane. */
export function renameAgent(s: Layout, from: string, to: string): Layout {
  const rename = (n: Tree): Tree =>
    'item' in n ? { ...n, item: renameItem(n.item, from, to) } : { ...n, a: rename(n.a), b: rename(n.b) }
  return { ...s, tabs: s.tabs.map((t) => ({ ...t, root: rename(t.root) })) }
}
export function agentOwner(item: Item) {
  return item.kind === 'chat' ? item.id : item.id.match(/^agents\/([^/]+)\/SOUL\.md$/)?.[1]
}
/** The saved tabs. One may show a file that is not there, because the list may still load. */
export function restore(items: Item[], storage: string): Layout {
  try {
    const saved: Layout = JSON.parse(localStorage.getItem(storage) || 'null')
    const valid = (n: Tree): boolean =>
      !!n.id &&
      ('item' in n
        ? typeof n.item.id === 'string'
        : Number.isFinite(n.ratio) && clamp(n.ratio) === n.ratio && valid(n.a) && valid(n.b))
    if (
      saved &&
      Array.isArray(saved.folded) &&
      Array.isArray(saved.tabs) &&
      (saved.tabs.length === 0 ? saved.active === '' : current(saved)) &&
      saved.tabs.every(
        (t) => valid(t.root) && focused(t) && typeof t.group === 'string' && typeof t.title === 'string',
      )
    ) {
      for (const tab of saved.tabs)
        for (const p of leaves(tab.root)) if (p.item.kind === 'chat') p.item.thread ??= 'main'
      return saved
    }
  } catch {
    /* Storage can be unavailable. */
  }
  const tabs = [items[0]].filter((i): i is Item => !!i).map((i) => tabFor(leaf(i)))
  return { tabs, active: tabs[0]?.id ?? '', folded: [] }
}
