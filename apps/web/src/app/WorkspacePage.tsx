import type { ReactNode } from 'react'
import { FolderIcon } from '@phosphor-icons/react'
import { Content, type ContentProps } from './Content'
import type { Rename } from '../domains/agents/renamedAgents'
import { FilesSidebar } from '../domains/workspace/FilesSidebar'
import { RailButton } from '../domains/workspace/sidebarShared'
import { Workspace, type WorkspaceRequest } from '../domains/workspace/Workspace'
import type { Agent, Chat, Doc, Item, Open } from '../shared/model'
import type { Modal } from './SpaceDialog'
import type { useRails } from './useRails'

export function WorkspacePage({
  hidden,
  rails,
  leftEdge,
  agents,
  renamed,
  chats,
  docs,
  filesError,
  focus,
  onFocus,
  request,
  open,
  openDialog,
  ...content
}: {
  hidden: boolean
  rails: ReturnType<typeof useRails>
  leftEdge: ReactNode
  agents: Agent[]
  renamed: Rename[]
  chats: Chat[]
  docs: Doc[]
  filesError: string | null
  focus: Item | null
  onFocus: (item: Item | null) => void
  request: WorkspaceRequest | null
  open: Open
  openDialog: (modal: Modal) => void
} & Pick<ContentProps, 'save' | 'loadFile' | 'createFile' | 'openLog'>) {
  const { compact, perScreen, right, setRight, drawer } = rails
  return (
    <div className="work-shell" hidden={hidden}>
      <div className="stage">
        <Workspace
          chats={chats}
          compact={compact}
          perScreen={perScreen}
          search={() => openDialog('Find anything')}
          tips={() => openDialog('Workspace tips')}
          browseFiles={() => {
            setRight(true)
            requestAnimationFrame(() =>
              document.querySelector<HTMLButtonElement>('.explorer :is(.tree-open, .file-tile)')?.focus(),
            )
          }}
          agents={agents}
          renamed={renamed}
          docs={docs}
          request={request}
          onFocus={onFocus}
          leftEdge={leftEdge}
          rightEdge={
            // An open drawer lies over the bar, so the button stays and the tabs do not jump.
            <div className="pw-edge" inert={right && drawer !== 'right'}>
              <RailButton title="Show files" label={!compact && 'Files'} click={() => setRight(true)}>
                <FolderIcon />
              </RailButton>
            </div>
          }
          renderItem={(item, key, threadCreated) => (
            <Content
              {...content}
              threadCreated={threadCreated}
              item={item}
              paneKey={key}
              agents={agents}
              docs={docs}
              open={open}
            />
          )}
        />
      </div>
      <FilesSidebar
        docs={docs}
        error={filesError}
        focus={focus}
        open={open}
        close={() => setRight(false)}
        create={() => openDialog('New file')}
        inert={!right}
      />
    </div>
  )
}
