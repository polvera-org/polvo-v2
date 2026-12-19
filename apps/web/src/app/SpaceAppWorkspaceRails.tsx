import type { PointerEvent } from 'react'
import { SidebarSimpleIcon } from '@phosphor-icons/react'
import type { Agent, Doc, Item } from '../shared/model'
import { Files, Roster, RailButton } from '../domains/workspace/Sidebars'
import type { Chat } from '../shared/chats'
import type { Modal } from './SpaceDialogs'
import type { Section } from '../domains/settings/Settings'
import type { SpacePage } from './useSpaceApp'

export function SpaceAppLeftRail({
  agents,
  chats,
  open,
  focus,
  toggle,
  setLeft,
  setDrawer,
  select,
  choose,
  go,
  resize,
  widths,
  setWidths,
}: {
  agents: Agent[]
  chats: Chat[]
  open: (item: Item, split?: boolean, keep?: boolean, fresh?: boolean) => void
  focus: Item | null
  toggle: (m: Modal) => void
  setLeft: (show: boolean) => void
  setDrawer: (d: 'left' | 'right' | null) => void
  select: (id: string) => void
  choose: (s: Section) => void
  go: (page: SpacePage) => void
  resize: (e: PointerEvent<HTMLDivElement>, side: 'left' | 'right') => void
  widths: { left: number; right: number }
  setWidths: (w: { left: number; right: number }) => void
}) {
  return (
    <>
      <Roster
        agents={agents}
        chats={chats}
        open={open}
        focus={focus}
        add={() => toggle('New agent')}
        close={() => setLeft(false)}
        fresh={(id) => open({ kind: 'chat', id }, false, false, true)}
        edit={(id) => {
          select(id)
          choose('Agents')
          setDrawer(null)
          go('Settings')
        }}
      />
      <div
        className="side-grip left"
        onPointerDown={(e) => resize(e, 'left')}
        onDoubleClick={() => setWidths({ ...widths, left: 226 })}
      />
    </>
  )
}

export function SpaceAppRightRail({
  docs,
  focus,
  open,
  setRight,
  toggle,
  resize,
  widths,
  setWidths,
}: {
  docs: Doc[]
  focus: Item | null
  open: (item: Item) => void
  setRight: (show: boolean) => void
  toggle: (m: Modal) => void
  resize: (e: PointerEvent<HTMLDivElement>, side: 'left' | 'right') => void
  widths: { left: number; right: number }
  setWidths: (w: { left: number; right: number }) => void
}) {
  return (
    <>
      <div
        className="side-grip right"
        onPointerDown={(e) => resize(e, 'right')}
        onDoubleClick={() => setWidths({ ...widths, right: 244 })}
      />
      <Files docs={docs} focus={focus} open={open} close={() => setRight(false)} create={() => toggle('New file')} />
    </>
  )
}

export function SpaceAppCollapsedRails({
  left,
  setLeft,
  right,
  setRight,
}: {
  left: boolean
  setLeft: (show: boolean) => void
  right: boolean
  setRight: (show: boolean) => void
}) {
  return (
    <>
      {!left && (
        <RailButton title="Show agents" click={() => setLeft(true)}>
          <SidebarSimpleIcon />
          <span className="rail-label">Agents</span>
        </RailButton>
      )}
      {!right && (
        <RailButton title="Show files" click={() => setRight(true)}>
          <SidebarSimpleIcon mirrored />
          <span className="rail-label">Files</span>
        </RailButton>
      )}
    </>
  )
}