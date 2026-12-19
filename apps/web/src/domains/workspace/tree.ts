import type { ReactNode } from 'react'
import type { Item } from '../../shared/model'
import { legacyMain, sessionKey } from '../../shared/chats'
import { planPath, previousPlanPath } from '../plans/flow'

export type Mode = 'open' | 'keep' | 'split' | 'new' | 'beside'
export const maxPanes = 8
export const minPreviewPaneWidth = 320
export type Leaf = { id: string; item: Item }
export type Branch = { id: string; vertical: boolean; ratio: number; a: Tree; b: Tree }
export type Tree = Leaf | Branch
export type Tab = { id: string; root: Tree; focus: string; group: string; title: string; preview?: boolean }
export type Layout = { tabs: Tab[]; active: string; folded: string[] }
export type Edge = 'left' | 'right' | 'top' | 'bottom' | 'center'
export type Choice = [ReactNode, () => void]
export const sameItem = (a: Item, b: Item) => a.kind === b.kind && a.id === b.id
export const external = 'application/x-polvo-item',
  paneDrag = 'application/x-polvo-pane',
  tabDrag = 'application/x-polvo-tab'
export const uid = () => crypto.randomUUID?.() ?? crypto.getRandomValues(new Uint32Array(4)).join('-')
export const leaf = (item: Item, fresh = false): Leaf => {
  const id = (fresh ? 'new-' : '') + uid()
  // Only the mock borrows a leaf ID for a fresh thread. Real thread IDs survive
  // moving, replacing or closing the pane, independently of the running job.
  return { id, item: fresh && item.kind === 'chat' ? { ...item, thread: id } : item }
}
export const tabFor = (root: Leaf): Tab => ({ id: uid(), root, focus: root.id, group: '', title: '' })
export const leaves = (n: Tree): Leaf[] => ('item' in n ? [n] : [...leaves(n.a), ...leaves(n.b)])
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
export function select(s: Layout, tab: Tab): Layout {
  return {
    active: tab.id,
    tabs: s.tabs.map((t) => (t.id === tab.id ? tab : t)),
    folded: s.folded.includes(tab.group) ? s.folded.filter((g) => g !== tab.group) : s.folded,
  }
}
export function remove(s: Layout, tab: Tab, pane?: Leaf): Layout {
  const root = pane && replace(tab.root, pane.id, null)
  if (root)
    return select(s, {
      ...tab,
      root,
      title: 'item' in root ? '' : tab.title,
      focus: pane.id === tab.focus ? leaves(root)[0]!.id : tab.focus,
    })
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
    preview: false,
    root: replace(tab.root, target.id, branch)!,
    focus: incomingFocus,
  })
}
export function open(s: Layout, item: Item, mode: Mode): Layout {
  const active = current(s)
  if (mode === 'open' || mode === 'keep' || mode === 'beside') {
    for (const tab of [active, ...s.tabs]) {
      if (!tab) continue
      const hit = [focused(tab), ...leaves(tab.root)].find(
        (p) => sameItem(p.item, item) && (p.item.thread ?? 'main') === (item.thread ?? 'main'),
      )
      if (hit)
        return select(s, { ...tab, preview: mode === 'open' ? tab.preview : false, focus: hit.id })
    }
    if (mode === 'open') {
      // Reuse a single slot, not the pane's conversation identity.
      const preview = s.tabs.find((t) => t.preview)
      const root = { item, id: `peek:${item.kind}:${item.id}:${item.thread ?? 'main'}` }
      return preview
        ? select(s, { ...preview, root, focus: root.id })
        : insert(s, { ...tabFor(root), preview: true })
    }
  }
  return (mode === 'split' || mode === 'beside') && active && leaves(active.root).length < maxPanes
    ? split(s, active, focused(active), leaf(item), 'right')
    : insert(s, tabFor(leaf(item, mode === 'new')))
}
export function agentOwner(item: Item) {
  return item.kind === 'chat' ? item.id : item.id.match(/^agents\/([^/]+)\/SOUL\.md$/)?.[1]
}
export function restore(items: Item[], storage: string, demo: boolean): Layout {
  try {
    const saved: Layout = JSON.parse(localStorage.getItem(storage) || 'null')
    if (demo && saved && !items.some((i) => i.id === previousPlanPath)) {
      for (const tab of saved.tabs)
        for (const pane of leaves(tab.root)) {
          if (pane.item.kind === 'file' && pane.item.id === previousPlanPath) pane.item.id = planPath
        }
    }
    const valid = (n: Tree): boolean =>
      !!n.id &&
      ('item' in n
        ? // Membership may have changed from another space. Prune those leaves on mount.
          !!agentOwner(n.item) || items.some((i) => sameItem(i, n.item))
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
      // Preserve earlier layouts whose pane ID doubled as a chat ID.
      const prefix = storage.slice(0, -'polvo.workspace.v2'.length)
      for (const tab of saved.tabs)
        for (const p of leaves(tab.root)) {
          if (p.item.kind === 'chat' && !p.item.thread) {
            p.item.thread =
              p.id !== legacyMain(prefix, p.item.id) &&
              localStorage.getItem(sessionKey(prefix, p.item.id, p.id))
                ? p.id
                : 'main'
          }
        }
      return saved
    }
  } catch {
    /* Storage can be unavailable. */
  }
  const tabs = [
    items[0],
    demo ? items.find((i) => i.kind === 'file') : undefined,
    demo ? items.filter((i) => i.kind === 'chat')[1] : undefined,
  ]
    .filter((i): i is Item => !!i)
    .map((i) => tabFor(leaf(i)))
  return { tabs, active: tabs[0]?.id ?? '', folded: [] }
}
