import type { ReactNode } from 'react'
import type { Agent, Doc, Item } from '../shared/model'
import { Workspace } from '../domains/workspace/Workspace'
import { Content, type ContentProps } from '../domains/chat/Content'
import type { Chat } from '../shared/chats'
import type { SpaceRequest } from './useSpaceApp'
import { SidebarSimpleIcon } from '@phosphor-icons/react'
import { RailButton } from '../domains/workspace/Sidebars'

export function SpaceAppWorkspaceStage({
  chats,
  width,
  toggle,
  setRight,
  agents,
  docs,
  request,
  onFocus,
  left,
  setLeft,
  right,
  setRight: setRightPane,
  createSkill,
  save,
  record,
  open,
  loadFile,
  reloadFile,
  createFile,
}: {
  chats: Chat[]
  width: number
  toggle: (m: import('./SpaceDialogs').Modal) => void
  setRight: (show: boolean) => void
  agents: Agent[]
  docs: Doc[]
  request: SpaceRequest | null
  onFocus: (item: Item | null) => void
  left: boolean
  setLeft: (show: boolean) => void
  right: boolean
  setRightPane: (show: boolean) => void
  createSkill: (agent: Agent, name: string, body: string) => string
  save: ContentProps['save']
  record: ContentProps['record']
  open: (item: Item, split?: boolean, keep?: boolean, fresh?: boolean) => void
  loadFile?: ContentProps['loadFile']
  reloadFile?: ContentProps['reloadFile']
  createFile?: ContentProps['createFile']
}) {
  return (
    <div className="stage">
      <Workspace
        chats={chats}
        compact={width <= 760}
        search={() => toggle('Find anything')}
        browseFiles={() => {
          setRight(true)
          requestAnimationFrame(() =>
            document.querySelector<HTMLButtonElement>('.explorer .tree-open')?.focus(),
          )
        }}
        agents={agents}
        docs={docs}
        request={request}
        onFocus={onFocus}
        leftEdge={
          !left && (
            <RailButton title="Show agents" click={() => setLeft(true)}>
              <SidebarSimpleIcon />
              <span className="rail-label">Agents</span>
            </RailButton>
          )
        }
        rightEdge={
          !right && (
            <RailButton title="Show files" click={() => setRightPane(true)}>
              <SidebarSimpleIcon mirrored />
              <span className="rail-label">Files</span>
            </RailButton>
          )
        }
        renderItem={(
          item: Item,
          key: string,
          header: (tools?: ReactNode) => ReactNode,
          previewPlan: (path: string) => void,
        ) => (
          <Content
            previewPlan={previewPlan}
            item={item}
            paneKey={key}
            record={record}
            createSkill={createSkill}
            header={header}
            agents={agents}
            docs={docs}
            save={save}
            open={open}
            loadFile={loadFile}
            reloadFile={reloadFile}
            createFile={createFile}
          />
        )}
      />
    </div>
  )
}