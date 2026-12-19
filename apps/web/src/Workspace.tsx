import { Fragment, useContext, useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { DragEvent, MouseEvent as ReactMouseEvent, ReactNode } from 'react'
import {
  CaretRightIcon,
  ColumnsIcon,
  DotsThreeIcon,
  DotsSixVerticalIcon,
  FileTextIcon,
  FolderOpenIcon,
  GraphIcon,
  PlusIcon,
  RowsIcon,
  MagnifyingGlassIcon,
  XIcon,
} from '@phosphor-icons/react'
import { Avatar } from './Avatar'
import { SpacePrefix, useStored, type Agent, type Doc, type Item } from './model'
import { legacyMain, sessionKey, type Chat } from './chats'
import { planPath, previousPlanPath } from './flow'
import './workspace.css'

type Mode = 'open' | 'keep' | 'split' | 'new' | 'beside'
const maxPanes = 8
const minPreviewPaneWidth = 320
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
type Leaf = { id: string; item: Item }
type Branch = { id: string; vertical: boolean; ratio: number; a: Tree; b: Tree }
type Tree = Leaf | Branch
type Tab = { id: string; root: Tree; focus: string; group: string; title: string; preview?: boolean }
type Layout = { tabs: Tab[]; active: string; folded: string[] }
type Edge = 'left' | 'right' | 'top' | 'bottom' | 'center'
type Choice = [ReactNode, () => void]
const sameItem = (a: Item, b: Item) => a.kind === b.kind && a.id === b.id
const external = 'application/x-polvo-item',
  paneDrag = 'application/x-polvo-pane',
  tabDrag = 'application/x-polvo-tab'
const uid = () => crypto.randomUUID?.() ?? crypto.getRandomValues(new Uint32Array(4)).join('-')
const leaf = (item: Item, fresh = false): Leaf => {
  const id = (fresh ? 'new-' : '') + uid()
  // Only the mock borrows a leaf ID for a fresh thread. Real thread IDs survive
  // moving, replacing or closing the pane, independently of the running job.
  return { id, item: fresh && item.kind === 'chat' ? { ...item, thread: id } : item }
}
const tabFor = (root: Leaf): Tab => ({ id: uid(), root, focus: root.id, group: '', title: '' })
const leaves = (n: Tree): Leaf[] => ('item' in n ? [n] : [...leaves(n.a), ...leaves(n.b)])
const focused = (t: Tab) => leaves(t.root).find((p) => p.id === t.focus)!
const current = (s: Layout) => s.tabs.find((t) => t.id === s.active)
const clamp = (v: number) => Math.min(0.85, Math.max(0.15, v))

function GroupGlyph({ tab }: { tab: Tab }) {
  function draw(node: Tree, x: number, y: number, w: number, h: number): ReactNode {
    if ('item' in node)
      return (
        <rect
          x={x + 1}
          y={y + 1}
          width={Math.max(1, w - 2)}
          height={Math.max(1, h - 2)}
          rx={1.2}
          stroke="currentColor"
          strokeWidth={1.2}
          fill={tab.focus === node.id ? 'currentColor' : 'none'}
        />
      )
    const dx = node.vertical ? 0 : w * node.ratio,
      dy = node.vertical ? h * node.ratio : 0
    return (
      <>
        {draw(node.a, x, y, dx || w, dy || h)}
        {draw(node.b, x + dx, y + dy, w - dx, h - dy)}
      </>
    )
  }
  return (
    <svg aria-hidden="true" className="pw-glyph" viewBox="0 0 24 18" width={22} height={17}>
      {draw(tab.root, 0, 0, 24, 18)}
    </svg>
  )
}
function replace(n: Tree, id: string, value: Tree | null): Tree | null {
  if (n.id === id) return value
  if ('item' in n) return n
  const a = replace(n.a, id, value),
    b = replace(n.b, id, value)
  return a && b ? { ...n, a, b } : a || b
}
function select(s: Layout, tab: Tab): Layout {
  return {
    active: tab.id,
    tabs: s.tabs.map((t) => (t.id === tab.id ? tab : t)),
    folded: s.folded.includes(tab.group) ? s.folded.filter((g) => g !== tab.group) : s.folded,
  }
}
function remove(s: Layout, tab: Tab, pane?: Leaf): Layout {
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
function insert(s: Layout, tab: Tab, target?: Tab, after = false) {
  const tabs = [...s.tabs]
  tabs.splice(target ? tabs.indexOf(target) + Number(after) : tabs.length, 0, tab)
  return select({ ...s, tabs }, tab)
}
function split(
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
function open(s: Layout, item: Item, mode: Mode): Layout {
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
function agentOwner(item: Item) {
  return item.kind === 'chat' ? item.id : item.id.match(/^agents\/([^/]+)\/SOUL\.md$/)?.[1]
}
function restore(items: Item[], storage: string, demo: boolean): Layout {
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

function edgeAt(e: DragEvent): Edge {
  const r = e.currentTarget.getBoundingClientRect()
  const x = (e.clientX - r.left) / r.width,
    y = (e.clientY - r.top) / r.height
  const min = Math.min(x, 1 - x, y, 1 - y)
  return min > 0.25
    ? 'center'
    : min === x
      ? 'left'
      : min === y
        ? 'top'
        : min === 1 - x
          ? 'right'
          : 'bottom'
}

function EmptyWorkspace({
  agents,
  openChat,
  browseFiles,
}: {
  agents: Agent[]
  openChat: (id: string) => void
  browseFiles: () => void
}) {
  const [lead, ...team] = agents
  function choice(agent: Agent) {
    const main = agent === lead
    return (
      <button
        key={agent.id}
        className={main ? 'pw-person pw-lead' : 'pw-person'}
        onClick={() => openChat(agent.id)}
        aria-label={`Open chat with ${agent.name}`}
      >
        <Avatar agent={agent} size={main ? 128 : 76} />
        <strong>{agent.name}</strong>
        <small>{agent.role}</small>
      </button>
    )
  }
  return (
    <section className="pw-empty" aria-label="Your team">
      <h2>Who do you need?</h2>
      {lead && choice(lead)}
      {team.length > 0 && <div className="pw-team">{team.map(choice)}</div>}
      <button className="pw-browse" onClick={browseFiles}>
        <FolderOpenIcon size={18} />
        Or browse your files
      </button>
    </section>
  )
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
  function tabView(t: Tab, index: number) {
    const p = focused(t),
      selected = t === active,
      g = t.group,
      hidden = folded.includes(g)
    const name = tabName(t)
    const members = leaves(t.root)
    const grouped = members.length > 1
    return (
      <Fragment key={t.id}>
        {g && tabs[index - 1]?.group !== g && (
          <button
            className="pw-group"
            aria-haspopup="menu"
            onKeyDown={menuKey}
            aria-expanded={!hidden}
            title={g}
            onClick={() =>
              set({ ...state, folded: hidden ? folded.filter((x) => x !== g) : [...folded, g] })
            }
            onContextMenu={(e) =>
              present(e, [
                ['Rename group', () => rename(g)],
                ['Ungroup tabs', () => rename(g, '')],
              ])
            }
            onDragOver={(e) => over(e, t.id, 'left')}
            onDrop={(e) => dropTab(e, t)}
          >
            <CaretRightIcon size={11} weight="bold" />
            {g}
          </button>
        )}
        {!hidden && (
          <div
            className="pw-tab"
            data-preview={!!t.preview}
            data-multipane={grouped}
            data-active={selected}
            data-group={!!g}
            data-drop={hint?.id === t.id ? hint.edge : undefined}
            draggable
            onDragStart={(e) => {
              draggingTab.current = t.id
              e.dataTransfer.setData(tabDrag, t.id)
            }}
            onDragEnd={() => {
              draggingTab.current = null
              hintAt(null)
            }}
            onContextMenu={(e) => actions(e, t)}
            onDragOver={(e) => over(e, t.id, afterMidpoint(e) ? 'right' : 'left')}
            onDrop={(e) => dropTab(e, t, afterMidpoint(e))}
            onAuxClick={(e) => {
              if (e.button === 1) set(remove(state, t))
            }}
          >
            <button
              role="tab"
              aria-selected={selected}
              aria-haspopup="menu"
              tabIndex={selected || folded.includes(active?.group ?? '') ? 0 : -1}
              title={
                grouped
                  ? `${name} · Group of ${members.length} panes · Double-click to rename`
                  : t.preview
                    ? `${p.item.kind === 'file' ? p.item.id : name} · Preview — double-click to keep`
                    : p.item.kind === 'file'
                      ? p.item.id
                      : name
              }
              onDoubleClick={() =>
                grouped ? renameTab(t) : set(select(state, { ...t, preview: false }))
              }
              onClick={() => set(select(state, t))}
              onKeyDown={(e) => {
                menuKey(e)
                if (e.key === 'Delete') {
                  set(remove(state, t))
                  requestAnimationFrame(() =>
                    strip.current?.querySelector<HTMLButtonElement>('[aria-selected=true]')?.focus(),
                  )
                  return
                }
                const buttons = Array.from(
                  strip.current!.querySelectorAll<HTMLButtonElement>('[role=tab]'),
                )
                const i = buttons.indexOf(e.currentTarget),
                  n = buttons.length
                const pos = (
                  { ArrowRight: (i + 1) % n, ArrowLeft: (i + n - 1) % n, Home: 0, End: n - 1 } as Record<
                    string,
                    number
                  >
                )[e.key]
                if (pos !== undefined) {
                  e.preventDefault()
                  buttons[pos]?.focus()
                  buttons[pos]?.click()
                }
              }}
            >
              {grouped ? <GroupGlyph tab={t} /> : icon(p.item)}
              <span>{name}</span>
              {grouped && <small aria-label={`${members.length} panes`}>{members.length}</small>}
            </button>
            <button
              className="pw-close"
              aria-label={`Close ${name}`}
              onClick={() => set(remove(state, t))}
            >
              <XIcon size={12} />
            </button>
          </div>
        )}
      </Fragment>
    )
  }
  // Flatten the split tree into keyed siblings so resizing, splitting and swapping preserve live views.
  const stageRef = useRef<HTMLDivElement>(null)
  const stage: ReactNode[] = []
  function place(t: Tab, n: Tree, x = 0, y = 0, w = 100, h = 100) {
    const style = { left: `${x}%`, top: `${y}%`, width: `${w}%`, height: `${h}%` }
    if ('item' in n) {
      const selected = t.focus === n.id
      const previewPlan = (path: string) => {
        const paneWidth = ((stageRef.current?.clientWidth ?? 0) * w) / 100
        const beside = !compact && paneWidth >= 2 * minPreviewPaneWidth
        set(
          open(
            select(state, { ...t, focus: n.id }),
            { kind: 'file', id: path },
            beside ? 'beside' : 'keep',
          ),
        )
      }
      const activate = () => {
        if (!selected) set(select(state, { ...t, focus: n.id }))
      }
      stage.push(
        <section
          key={n.id}
          aria-label={label(n.item)}
          style={style}
          className="pw-pane"
          data-active={selected}
          data-drop={hint?.id === n.id ? hint.edge : undefined}
          onChange={t.preview ? () => set(select(state, { ...t, preview: false })) : undefined}
          onSubmit={t.preview ? () => set(select(state, { ...t, preview: false })) : undefined}
          onPointerDownCapture={activate}
          onFocusCapture={activate}
          onDragOver={(e) => {
            const edge = edgeAt(e)
            if (e.dataTransfer.types.includes(tabDrag)) {
              if (draggingTab.current === t.id) return
              over(e, n.id, edge === 'center' ? 'right' : edge)
            } else over(e, n.id, edge)
          }}
          onDrop={(e) => dropPane(e, t, n)}
        >
          {renderItem(
            n.item,
            n.id,
            (tools) => (
              <header
                className="pw-handle"
                draggable={'a' in t.root}
                onDragStart={(e) => e.dataTransfer.setData(paneDrag, n.id)}
              >
                {'a' in t.root && <DotsSixVerticalIcon size={15} aria-label="Drag pane" />}
                <span title={n.item.kind === 'file' ? n.item.id : label(n.item)}>{label(n.item)}</span>
                {tools}
                {compact && 'a' in t.root && (
                  <button
                    aria-label="Next pane"
                    onClick={() => {
                      const list = leaves(t.root)
                      set(select(state, { ...t, focus: list[(list.indexOf(n) + 1) % list.length].id }))
                    }}
                  >
                    Next
                  </button>
                )}
                <button
                  title="Split right"
                  aria-label="Split right"
                  onClick={() => set(split(state, t, n, leaf(n.item, n.item.kind === 'chat'), 'right'))}
                >
                  <ColumnsIcon size={15} />
                </button>
                <button
                  title="Split down"
                  aria-label="Split down"
                  onClick={() => set(split(state, t, n, leaf(n.item, n.item.kind === 'chat'), 'bottom'))}
                >
                  <RowsIcon size={15} />
                </button>
                {'a' in t.root && (
                  <button
                    aria-label="Close pane"
                    title="Close pane"
                    onClick={() => set(remove(state, t, n))}
                  >
                    <XIcon size={13} />
                  </button>
                )}
              </header>
            ),
            previewPlan,
          )}
        </section>,
      )
      return
    }
    const v = n.vertical,
      dx = v ? 0 : w * n.ratio,
      dy = v ? h * n.ratio : 0
    place(t, n.a, x, y, dx || w, dy || h)
    place(t, n.b, x + dx, y + dy, w - dx, h - dy)
    const resize = (ratio: number) =>
      set(select(state, { ...t, root: replace(t.root, n.id, { ...n, ratio: clamp(ratio) })! }))
    stage.push(
      <div
        key={n.id}
        className="pw-divider"
        role="separator"
        aria-label="Resize panes"
        tabIndex={0}
        aria-orientation={v ? 'horizontal' : 'vertical'}
        aria-valuenow={Math.round(n.ratio * 100)}
        aria-valuemin={15}
        aria-valuemax={85}
        style={{
          ...style,
          left: `${x + dx}%`,
          top: `${y + dy}%`,
          ...(v ? { height: 7 } : { width: 7 }),
        }}
        onDoubleClick={() => resize(0.5)}
        onPointerDown={(e) => {
          e.preventDefault()
          e.currentTarget.setPointerCapture(e.pointerId)
        }}
        onPointerMove={(e) => {
          if (!e.currentTarget.hasPointerCapture(e.pointerId)) return
          const r = e.currentTarget.parentElement!.getBoundingClientRect()
          resize(
            v
              ? (((e.clientY - r.top) * 100) / r.height - y) / h
              : (((e.clientX - r.left) * 100) / r.width - x) / w,
          )
        }}
        onKeyDown={(e) => {
          if (e.key === (v ? 'ArrowUp' : 'ArrowLeft')) resize(n.ratio - 0.05)
          if (e.key === (v ? 'ArrowDown' : 'ArrowRight')) resize(n.ratio + 0.05)
        }}
      />,
    )
  }
  if (active) place(active, compact ? focused(active) : active.root)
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
