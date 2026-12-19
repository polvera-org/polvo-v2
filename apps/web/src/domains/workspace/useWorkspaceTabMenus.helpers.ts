import type { Item } from '../../shared/model'
import { type Tab, type Layout, select, leaves } from './tree'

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