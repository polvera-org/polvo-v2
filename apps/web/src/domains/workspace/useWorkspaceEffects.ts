import { useEffect, useLayoutEffect, type RefObject } from 'react'
import type { Item } from '../../shared/model'
import { holdFocus } from '../../ui/holdFocus'
import type { Rename } from '../agents/renamedAgents'
import { agentOwner, leaves, remove, renameItem, replace, sameItem, focused, open, type Layout, type Mode } from './tree'

export function useWorkspaceOpenRequest(
  request: { item: Item; mode: Mode; seq: number } | null,
  seq: RefObject<number | undefined>,
  set: (value: Layout | ((prev: Layout) => Layout)) => void,
  show: (value: null) => void,
  stage: RefObject<HTMLDivElement | null>,
  compact: boolean,
) {
  useLayoutEffect(() => {
    if (request && request.seq !== seq.current) {
      seq.current = request.seq
      set((s) => open(s, request.item, request.mode, stage.current, compact))
      show(null)
      // What asked for it can leave the screen with its tab: the keyboard then goes on from the pane that opened.
      // After this commit, which does not show that pane yet.
      if (request.mode === 'split')
        queueMicrotask(() => {
          const pane = stage.current?.querySelector<HTMLElement>('.pw-pane[data-active="true"]')
          if (pane && document.activeElement === document.body) holdFocus(pane)
        })
    }
  }, [request, seq, set, show, stage, compact])
}

export function useWorkspacePersistence(
  state: Layout,
  focus: ReturnType<typeof focused> | false | undefined,
  storage: string,
  onFocus: (item: Item | null) => void,
  setRecent: (fn: (prev: Item[]) => Item[]) => void,
  last: RefObject<string>,
) {
  useEffect(() => {
    try {
      localStorage.setItem(storage, JSON.stringify(state))
    } catch {
      /* Private browsing */
    }
    const shown = focus ? `${focus.id} ${focus.item.id} ${focus.item.thread ?? ''}` : ''
    if (!focus) {
      last.current = ''
      onFocus(null)
    } else if (last.current !== shown) {
      // A pane's chat changes when a new chat is saved and when its chat is deleted, and its agent can get another id.
      last.current = shown
      onFocus(focus.item)
      if (focus.item.kind !== 'pick')
        setRecent((prev) =>
          [
            { kind: focus.item.kind, id: focus.item.id },
            ...prev.filter((i) => !sameItem(i, focus.item)),
          ].slice(0, 5),
        )
    }
  }, [state, focus, onFocus, storage, setRecent, last])
}

export function useWorkspaceMenuPosition(
  menu: { x: number; y: number } | null,
  popup: RefObject<HTMLDivElement | null>,
  show: (value: null) => void,
) {
  useLayoutEffect(() => {
    const el = popup.current
    if (!menu || !el) return
    el.style.left = `${Math.max(6, Math.min(menu.x, innerWidth - el.offsetWidth - 6))}px`
    el.style.top = `${Math.max(6, Math.min(menu.y, innerHeight - el.offsetHeight - 6))}px`
    el.querySelector('button')?.focus()
    const outside = (e: Event) => {
      if (!el.contains(e.target as Node)) show(null)
    }
    document.addEventListener('pointerdown', outside)
    document.addEventListener('focusin', outside)
    return () => {
      document.removeEventListener('pointerdown', outside)
      document.removeEventListener('focusin', outside)
    }
  }, [menu, popup, show])
}

export function useWorkspaceRenamedRecent(renamed: Rename[], setRecent: (fn: (prev: Item[]) => Item[]) => void) {
  useLayoutEffect(() => {
    if (renamed.length)
      setRecent((prev) => renamed.reduce((items, { from, to }) => items.map((i) => renameItem(i, from, to)), prev))
  }, [renamed, setRecent])
}

export function useWorkspaceAgentPrune(agents: import('../../shared/model').Agent[], set: (value: Layout | ((prev: Layout) => Layout)) => void) {
  useLayoutEffect(() => {
    set((previous) => {
      let next = previous
      for (const tab of previous.tabs) {
        let root: import('./tree').Tree | null = tab.root
        for (const pane of leaves(tab.root)) {
          const owner = agentOwner(pane.item)
          if (root && owner && !agents.some((a) => a.id === owner)) root = replace(root, pane.id, null)
        }
        if (!root) next = remove(next, tab)
        else if (root !== tab.root) {
          const remaining = leaves(root)
          const focusId = remaining.some((p) => p.id === tab.focus) ? tab.focus : remaining[0].id
          next = {
            ...next,
            tabs: next.tabs.map((t) =>
              t === tab ? { ...t, root, focus: focusId, title: remaining.length === 1 ? '' : t.title } : t,
            ),
          }
        }
      }
      return next
    })
  }, [agents, set])
}

export function useWorkspaceTabScroll(
  activeId: string | undefined,
  tabCount: number,
  folded: string[],
  strip: RefObject<HTMLDivElement | null>,
) {
  useLayoutEffect(() => {
    const tab = strip.current?.querySelector('.pw-tab[data-active="true"]')
    if (!tab) return
    // Also when its name grows or the window narrows.
    const observer = new ResizeObserver(() => tab.scrollIntoView({ block: 'nearest', inline: 'nearest' }))
    observer.observe(strip.current!)
    observer.observe(tab)
    return () => observer.disconnect()
  }, [activeId, tabCount, folded, strip])
}