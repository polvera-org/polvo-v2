import type { ReactNode } from 'react'
import { CaretRightIcon, XIcon } from '@phosphor-icons/react'
import { focused, leaves, remove, select, tabDrag, type Tab } from './tree'
import { GroupGlyph } from './WorkspaceGroupGlyph'
import type { PaneLayoutHost } from './WorkspacePaneLayout'
import { Button } from '../../ui/Button'

export function WorkspaceTabGroupHeader({
  ctx,
  t,
  index,
  g,
  hidden,
}: {
  ctx: PaneLayoutHost
  t: Tab
  index: number
  g: string
  hidden: boolean
}) {
  const { state, set, tabs, folded, menuKey, present, over, dropTab, rename } = ctx
  if (!g || tabs[index - 1]?.group === g) return null
  return (
    <Button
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
    </Button>
  )
}

export function WorkspaceTabRow({
  ctx,
  t,
  selected,
}: {
  ctx: PaneLayoutHost & { active: Tab | undefined }
  t: Tab
  selected: boolean
}) {
  const p = focused(t)
  const name = ctx.tabName(t)
  const members = leaves(t.root)
  const grouped = members.length > 1
  const {
    state,
    set,
    folded,
    hint,
    hintAt,
    draggingTab,
    strip,
    menuKey,
    actions,
    over,
    dropTab,
    afterMidpoint,
    renameTab,
    icon,
    active,
  } = ctx
  return (
    <div
      className="pw-tab"
      data-preview={!!t.preview}
      data-multipane={grouped}
      data-active={selected}
      data-group={!!t.group}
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
      <WorkspaceTabButton
        t={t}
        p={p}
        selected={selected}
        grouped={grouped}
        name={name}
        members={members}
        state={state}
        set={set}
        folded={folded}
        activeGroup={active?.group ?? ''}
        strip={strip}
        menuKey={menuKey}
        renameTab={renameTab}
        icon={icon}
      />
      <Button className="pw-close" aria-label={`Close ${name}`} onClick={() => set(remove(state, t))}>
        <XIcon size={12} />
      </Button>
    </div>
  )
}

function WorkspaceTabButton({
  t,
  p,
  selected,
  grouped,
  name,
  members,
  state,
  set,
  folded,
  activeGroup,
  strip,
  menuKey,
  renameTab,
  icon,
}: {
  t: Tab
  p: ReturnType<typeof focused>
  selected: boolean
  grouped: boolean
  name: string
  members: ReturnType<typeof leaves>
  state: PaneLayoutHost['state']
  set: PaneLayoutHost['set']
  folded: string[]
  activeGroup: string
  strip: PaneLayoutHost['strip']
  menuKey: PaneLayoutHost['menuKey']
  renameTab: PaneLayoutHost['renameTab']
  icon: (i: import('../../shared/model').Item) => ReactNode
}) {
  return (
    <Button
      role="tab"
      aria-selected={selected}
      aria-haspopup="menu"
      tabIndex={selected || folded.includes(activeGroup) ? 0 : -1}
      title={
        grouped
          ? `${name} · Group of ${members.length} panes · Double-click to rename`
          : t.preview
            ? `${p.item.kind === 'file' ? p.item.id : name} · Preview — double-click to keep`
            : p.item.kind === 'file'
              ? p.item.id
              : name
      }
      onDoubleClick={() => (grouped ? renameTab(t) : set(select(state, { ...t, preview: false })))}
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
        const buttons = Array.from(strip.current!.querySelectorAll<HTMLButtonElement>('[role=tab]'))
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
    </Button>
  )
}