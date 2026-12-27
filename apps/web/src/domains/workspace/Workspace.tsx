import type { Rename } from '../agents/renamedAgents'
import { DotsThreeIcon, PlusIcon } from '@phosphor-icons/react'
import type { ReactNode } from 'react'
import { type Agent, type Doc, type Item, type Chat } from '../../shared/model'
import './workspace.css'
import { select, type Mode } from './tree'
import { EmptyWorkspace } from './WorkspaceEmpty'
import { WorkspaceScreens } from './WorkspaceScreens'
import { WorkspaceContextMenu } from './WorkspaceContextMenu'
import { useWorkspace } from './useWorkspace'
import { Button } from '../../ui/Button'

export type WorkspaceRequest = { item: Item; mode: Mode; seq: number }

export type WorkspaceProps = {
  chats: Chat[]
  compact: boolean
  /** How many panes a phone stacks on one screen. */
  perScreen: number
  agents: Agent[]
  /** The agents that got another id since the last answer of the server. */
  renamed: Rename[]
  docs: Doc[]
  request: WorkspaceRequest | null
  search: () => void
  browseFiles: () => void
  tips: () => void
  leftEdge: ReactNode
  rightEdge: ReactNode
  renderItem: (
    item: Item,
    key: string,
    threadCreated: (thread: string) => void,
  ) => ReactNode
  onFocus: (item: Item | null) => void
}

export function Workspace(props: WorkspaceProps) {
  const w = useWorkspace(props)
  const fab = props.compact && !w.active
  return (
    <div
      className="pw-workspace"
      onDragEnd={() => w.hintAt(null)}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) w.hintAt(null)
      }}
    >
      <div className="pw-bar" onDragOver={(e) => w.over(e, 'bar', 'right')} onDrop={(e) => w.dropTab(e)}>
        {props.leftEdge}
        <div
          className="pw-strip"
          role="tablist"
          aria-label="Workspace tabs"
          ref={w.strip}
          onWheel={(e) => {
            if (!e.deltaX) e.currentTarget.scrollLeft += e.deltaY
          }}
        >
          {w.tabs.map(w.tabView)}
        </div>
        {!fab && (
          <Button
            className="pw-add"
            title="New tab"
            aria-label="New tab"
            aria-haspopup="menu"
            onClick={w.picker}
          >
            <PlusIcon size={17} />
          </Button>
        )}
        <div className="pw-tools">
          <Button
            title="Tab actions and groups"
            aria-label="Tab actions and groups"
            aria-haspopup="menu"
            onClick={w.more}
          >
            <DotsThreeIcon size={19} weight="bold" />
          </Button>
          {props.rightEdge}
        </div>
      </div>
      {props.compact && w.active && (
        <WorkspaceScreens
          tab={w.active}
          perScreen={props.perScreen}
          label={w.label}
          show={(tab) => w.set((s) => select(s, tab))}
        />
      )}
      <div
        ref={w.stageRef}
        className="pw-stage"
        role="tabpanel"
        aria-label={w.active?.title || (w.focus ? w.label(w.focus.item) : 'Empty workspace')}
        onDragOver={(e) => w.over(e)}
        onDrop={(e) => {
          const i = w.dragged(e)
          if (!w.active && i) w.set(w.openItem(i, 'open'))
          w.hintAt(null)
        }}
      >
        {w.active ? (
          w.stage
        ) : (
          <EmptyWorkspace
            agents={props.agents}
            browseFiles={props.browseFiles}
            openChat={(id) => w.set(w.openItem({ kind: 'chat', id }, 'open'))}
          />
        )}
        {fab && (
          <Button className="pw-fab" aria-label="New tab" aria-haspopup="menu" onClick={w.picker}>
            <PlusIcon size={24} />
          </Button>
        )}
      </div>
      <WorkspaceContextMenu menu={w.menu} popup={w.popup} show={w.show} />
    </div>
  )
}