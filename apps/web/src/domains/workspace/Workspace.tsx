import { DotsThreeIcon, PlusIcon } from '@phosphor-icons/react'
import type { ReactNode } from 'react'
import { type Agent, type Doc, type Item, type Chat } from '../../shared/model'
import './workspace.css'
import { type Mode } from './tree'
import { EmptyWorkspace } from './WorkspaceEmpty'
import { WorkspaceContextMenu } from './WorkspaceContextMenu'
import { useWorkspace } from './useWorkspace'
import { Button } from '../../ui/Button'

export type WorkspaceRequest = { item: Item; mode: Mode; seq: number }

export type WorkspaceProps = {
  chats: Chat[]
  compact: boolean
  agents: Agent[]
  docs: Doc[]
  request: WorkspaceRequest | null
  search: () => void
  browseFiles: () => void
  leftEdge: ReactNode
  rightEdge: ReactNode
  renderItem: (
    item: Item,
    key: string,
    header: (tools?: ReactNode) => ReactNode,
    previewPlan: (path: string) => void,
    threadCreated: (thread: string) => void,
  ) => ReactNode
  onFocus: (item: Item | null) => void
}

export function Workspace(props: WorkspaceProps) {
  const w = useWorkspace(props)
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
        <Button
          className="pw-add"
          title="New tab"
          aria-label="New tab"
          aria-haspopup="menu"
          onClick={w.picker}
        >
          <PlusIcon size={17} />
        </Button>
        <div className="pw-tools">
          {w.active && (
            <Button
              title="Tab actions and groups"
              aria-label="Tab actions and groups"
              onClick={(e) => w.actions(e, w.active!)}
            >
              <DotsThreeIcon size={19} weight="bold" />
            </Button>
          )}
          {props.rightEdge}
        </div>
      </div>
      <div
        ref={w.stageRef}
        className="pw-stage"
        role="tabpanel"
        aria-label={w.active?.title || (w.focus ? w.label(w.focus.item) : 'Empty workspace')}
        onDragOver={(e) => w.over(e)}
        onDrop={(e) => {
          const i = w.dragged(e)
          if (!w.active && i) w.set(w.openItem(i, 'keep'))
          w.hintAt(null)
        }}
      >
        {w.active ? (
          w.stage
        ) : (
          <EmptyWorkspace
            agents={props.agents}
            browseFiles={props.browseFiles}
            openChat={(id) => w.set(w.openItem({ kind: 'chat', id }, 'keep'))}
          />
        )}
      </div>
      <WorkspaceContextMenu menu={w.menu} popup={w.popup} show={w.show} />
    </div>
  )
}