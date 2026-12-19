import { Fragment, useRef, type DragEvent, type ReactNode } from 'react'
import {
  CaretRightIcon,
  ColumnsIcon,
  DotsSixVerticalIcon,
  RowsIcon,
  XIcon,
} from '@phosphor-icons/react'
import {
  clamp,
  focused,
  leaf,
  leaves,
  minPreviewPaneWidth,
  open,
  paneDrag,
  remove,
  replace,
  select,
  split,
  tabDrag,
  type Layout,
  type Leaf,
  type Tab,
  type Tree,
} from './tree'
import { GroupGlyph } from './WorkspaceGroupGlyph'
import { edgeAt } from './workspaceDrag'
import type { Item } from '../../shared/model'

export type PaneLayoutHost = {
  state: Layout
  set: (value: Layout | ((prev: Layout) => Layout)) => void
  compact: boolean
  active: Tab | undefined
  tabs: Tab[]
  folded: string[]
  hint: { id: string; edge: import('./tree').Edge } | null
  hintAt: (value: PaneLayoutHost['hint']) => void
  draggingTab: React.MutableRefObject<string | null>
  strip: React.RefObject<HTMLDivElement | null>
  menuKey: (e: React.KeyboardEvent<HTMLElement>) => void
  present: (e: React.MouseEvent<HTMLElement>, choices: import('./tree').Choice[]) => void
  over: (e: DragEvent, id?: string, edge?: import('./tree').Edge) => void
  dropTab: (e: DragEvent, target?: Tab, after?: boolean) => void
  dropPane: (e: DragEvent, t: Tab, p: Leaf) => void
  afterMidpoint: (e: DragEvent) => boolean
  actions: (e: React.MouseEvent<HTMLElement>, t: Tab) => void
  rename: (group: string, name?: string | undefined) => void
  renameTab: (t: Tab) => void
  tabName: (t: Tab) => string
  icon: (i: Item) => ReactNode
  label: (i: Item) => string
  renderItem: (
    item: Item,
    key: string,
    header: (tools?: ReactNode) => ReactNode,
    previewPlan: (path: string) => void,
  ) => ReactNode
}

export function useWorkspacePaneLayout(host: PaneLayoutHost) {
  const {
    state,
    set,
    compact,
    active,
    tabs,
    folded,
    hint,
    hintAt,
    draggingTab,
    strip,
    menuKey,
    present,
    over,
    dropTab,
    dropPane,
    afterMidpoint,
    actions,
    rename,
    renameTab,
    tabName,
    icon,
    label,
    renderItem,
  } = host

  const stageRef = useRef<HTMLDivElement>(null)
  const stage: ReactNode[] = []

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

  function layoutPanes() {
    stage.length = 0
    if (active) place(active, compact ? focused(active) : active.root)
  }

  return { stageRef, stage, tabView, layoutPanes }
}