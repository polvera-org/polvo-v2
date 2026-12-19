import { Fragment, useContext, useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { DragEvent, MouseEvent as ReactMouseEvent, ReactNode } from 'react'
import {
  CaretRightIcon,
  ColumnsIcon,
  DotsThreeIcon,
  DotsSixVerticalIcon,
  FileTextIcon,
  GraphIcon,
  PlusIcon,
  RowsIcon,
  MagnifyingGlassIcon,
  XIcon,
} from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import { SpacePrefix, useStored, type Agent, type Doc, type Item } from '../../shared/model'
import { type Chat } from '../../shared/chats'
import './workspace.css'
import {
  type Mode,
  type Tab,
  type Tree,
  type Edge,
  type Choice,
  type Leaf,
  sameItem,
  external,
  paneDrag,
  tabDrag,
  leaf,
  tabFor,
  leaves,
  focused,
  current,
  clamp,
  replace,
  select,
  remove,
  insert,
  split,
  open,
  agentOwner,
  restore,
} from './tree'
import { EmptyWorkspace } from './WorkspaceEmpty'
import { edgeAt } from './workspaceDrag'
import { useWorkspacePaneLayout } from './WorkspacePaneLayout'

type Props = {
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

export function Workspace({
  chats,
  compact,
  agents,
  docs,
  request,
  renderItem,
  search,
  browseFiles,
  onFocus,
  leftEdge,
  rightEdge,
}: Props) {
  const items: Item[] = [
    ...agents.map((a) => ({ kind: 'chat' as const, id: a.id })),
    ...docs.map((d) => ({ kind: 'file' as const, id: d.path })),
  ]
  const prefix = useContext(SpacePrefix)
  const storage = prefix + 'polvo.workspace.v2'
  const [state, set] = useState(() => restore(items, storage, !prefix))
  // Deleting an agent closes only its chat and identity panes, including in inactive groups.
  useLayoutEffect(() => {
    set((previous) => {
      let next = previous
      for (const tab of previous.tabs) {
        let root: Tree | null = tab.root
        for (const pane of leaves(tab.root)) {
          const owner = agentOwner(pane.item)
          if (root && owner && !agents.some((a) => a.id === owner)) root = replace(root, pane.id, null)
        }
        if (!root) next = remove(next, tab)
        else if (root !== tab.root) {
          const remaining = leaves(root)
          const focus = remaining.some((p) => p.id === tab.focus) ? tab.focus : remaining[0].id
          next = {
            ...next,
            tabs: next.tabs.map((t) =>
              t === tab ? { ...t, root, focus, title: remaining.length === 1 ? '' : t.title } : t,
            ),
          }
        }
      }
      return next
    })
  }, [agents])
  const [recent, setRecent] = useStored<Item[]>(
    'recent',
    prefix
      ? []
      : [items[0], items[agents.length], items[1], items[agents.length + 1], items[2]].filter(Boolean),
  )
  const [menu, show] = useState<{
    x: number
    y: number
    choices: Choice[]
    trigger: HTMLElement
  } | null>(null)
  const [hint, hintAt] = useState<{ id: string; edge: Edge } | null>(null)
  const popup = useRef<HTMLDivElement>(null),
    strip = useRef<HTMLDivElement>(null)
  const seq = useRef<number | undefined>(undefined),
    last = useRef('')
  const menuKey = (e: React.KeyboardEvent<HTMLElement>) => {
    if (e.key !== 'ContextMenu' && !(e.shiftKey && e.key === 'F10')) return
    e.preventDefault()
    e.currentTarget.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))
  }
  const { tabs, folded } = state,
    active = current(state),
    focus = active && focused(active)
  const groups = [...new Set(tabs.map((t) => t.group).filter(Boolean))]
  const agent = (i: Item) => (i.kind === 'chat' ? agents.find((a) => a.id === i.id) : undefined)
  const label = (i: Item) => {
    const a = agent(i)
    if (!a) return i.id.split('/').pop()!
    if (!i.thread || i.thread === 'main') return a.name
    const chat = chats.find((c) => c.agent === i.id && c.thread === i.thread)
    return `${a.name} · ${chat?.title ?? 'New chat'}`
  }
  function icon(i: Item) {
    const a = agent(i)
    if (i.kind === 'file' && /\.plan$/i.test(i.id)) return <GraphIcon size={17} color="var(--accent)" />
    return a ? <Avatar agent={a} size={21} /> : <FileTextIcon size={17} color="var(--accent)" />
  }
  useLayoutEffect(() => {
    if (request && request.seq !== seq.current) {
      seq.current = request.seq
      set((s) => open(s, request.item, request.mode))
      show(null)
    }
  }, [request])
  useEffect(() => {
    try {
      localStorage.setItem(storage, JSON.stringify(state))
    } catch {
      /* Private browsing */
    }
    if (!focus) {
      last.current = ''
      onFocus(null)
    } else if (last.current !== focus.id) {
      last.current = focus.id
      onFocus(focus.item)
      setRecent((prev) =>
        [
          { kind: focus.item.kind, id: focus.item.id },
          ...prev.filter((i) => !sameItem(i, focus.item)),
        ].slice(0, 5),
      )
    }
  }, [state, focus, onFocus, storage, setRecent])
  useLayoutEffect(() => {
    strip.current
      ?.querySelector('[aria-selected="true"]')
      ?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [active?.id, tabs.length, folded])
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
  }, [menu])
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
  function tabName(t: Tab) {
    if (t.title) return t.title
    const names = leaves(t.root).map((p) => label(p.item))
    return names.length <= 2 ? names.join(' + ') : `${names.slice(0, 2).join(', ')} +${names.length - 2}`
  }
  function renameTab(t: Tab) {
    const title = window.prompt('a' in t.root ? 'Group name' : 'Tab name', tabName(t))?.trim()
    if (title !== undefined) set(select(state, { ...t, title, preview: false }))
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
  const draggingTab = useRef<string | null>(null)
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
    e.preventDefault()
    e.stopPropagation()
    hintAt(null)
    const source = tabs.find((tab) => tab.id === e.dataTransfer.getData(tabDrag))
    if (source) {
      if (source.id === t.id) return
      const edge = edgeAt(e)
      // Move the whole tree in one update, preserving pane IDs, sessions and split ratios.
      set(
        split(
          remove(state, source),
          t,
          p,
          source.root,
          edge === 'center' ? 'right' : edge,
          source.focus,
        ),
      )
      return
    }
    const paneId = e.dataTransfer.getData(paneDrag)
    const from = leaves(t.root).find((x) => x.id === paneId),
      item = dragged(e),
      edge = edgeAt(e)
    if (from === p) return
    if (from && edge === 'center') {
      const swap = (n: Tree): Tree =>
        'item' in n ? (n === from ? p : n === p ? from : n) : { ...n, a: swap(n.a), b: swap(n.b) }
      set(select(state, { ...t, root: swap(t.root), focus: from.id }))
    } else if (from || item) {
      const base = from ? { ...t, root: replace(t.root, from.id, null)! } : t
      set(split(state, base, p, from ?? leaf(item!), edge))
    }
  }
  const { stageRef, stage, tabView, layoutPanes } = useWorkspacePaneLayout({
    state, set, compact, active, tabs, folded, hint, hintAt, draggingTab, strip, menuKey,
    present, over, dropTab, dropPane, afterMidpoint, actions, rename, renameTab, tabName, icon, label, renderItem,
  })
  layoutPanes()
  return (
    <div
      className="pw-workspace"
      onDragEnd={() => hintAt(null)}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) hintAt(null)
      }}
    >
      <div className="pw-bar" onDragOver={(e) => over(e, 'bar', 'right')} onDrop={(e) => dropTab(e)}>
        {leftEdge}
        <div
          className="pw-strip"
          role="tablist"
          aria-label="Workspace tabs"
          ref={strip}
          onWheel={(e) => {
            if (!e.deltaX) e.currentTarget.scrollLeft += e.deltaY
          }}
        >
          {tabs.map(tabView)}
        </div>
        <button
          className="pw-add"
          title="New tab"
          aria-label="New tab"
          aria-haspopup="menu"
          onClick={picker}
        >
          <PlusIcon size={17} />
        </button>
        <div className="pw-tools">
          {active && (
            <button
              title="Tab actions and groups"
              aria-label="Tab actions and groups"
              onClick={(e) => actions(e, active)}
            >
              <DotsThreeIcon size={19} weight="bold" />
            </button>
          )}
          {rightEdge}
        </div>
      </div>
      <div
        ref={stageRef}
        className="pw-stage"
        role="tabpanel"
        aria-label={active?.title || (focus ? label(focus.item) : 'Empty workspace')}
        onDragOver={(e) => over(e)}
        onDrop={(e) => {
          const i = dragged(e)
          if (!active && i) set(open(state, i, 'keep'))
          hintAt(null)
        }}
      >
        {active ? (
          stage
        ) : (
          <EmptyWorkspace
            agents={agents}
            browseFiles={browseFiles}
            openChat={(id) => set(open(state, { kind: 'chat', id }, 'keep'))}
          />
        )}
      </div>
      {menu && (
        <div
          className="pw-menu"
          ref={popup}
          role="menu"
          aria-label="Workspace actions"
          onKeyDown={(e) => {
            if (e.key === 'Escape') {
              e.preventDefault()
              e.stopPropagation()
              show(null)
              menu.trigger.focus()
              return
            }
            const buttons = Array.from(e.currentTarget.querySelectorAll('button')),
              i = buttons.indexOf(document.activeElement as HTMLButtonElement),
              n = buttons.length
            const next = (
              { ArrowDown: (i + 1) % n, ArrowUp: (i + n - 1) % n, Home: 0, End: n - 1 } as Record<
                string,
                number
              >
            )[e.key]
            if (next !== undefined) {
              e.preventDefault()
              buttons[next]?.focus()
            }
          }}
        >
          {menu.choices.map(([text, run], i) => (
            <button
              role="menuitem"
              key={i}
              onClick={() => {
                show(null)
                run()
              }}
            >
              {text}
            </button>
          ))}
        </div>
      )}
    </div>
  )
}
