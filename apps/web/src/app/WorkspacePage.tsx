import type { ReactNode } from 'react'
import { FolderIcon, SidebarSimpleIcon } from '@phosphor-icons/react'
import { Content, type ContentProps } from './Content'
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
  chats,
  docs,
  filesError,
  focus,
  onFocus,
  request,
  open,
  openDialog,
  files,
  ...content
}: {
  hidden: boolean
  rails: ReturnType<typeof useRails>
  leftEdge: ReactNode
  agents: Agent[]
  chats: Chat[]
  docs: Doc[]
  filesError: string | null
  focus: Item | null
  onFocus: (item: Item | null) => void
  request: WorkspaceRequest | null
  open: Open
  openDialog: (modal: Modal) => void
  /** Shows the files panel. */
  files: boolean
} & Pick<ContentProps, 'save' | 'loadFile' | 'createFile'>) {
  const { compact, perScreen, right, setRight, drawer, grip } = rails
  return (
    <div className="work-shell" hidden={hidden}>
      <div className="stage">
        <Workspace
          chats={chats}
          compact={compact}
          perScreen={perScreen}
          search={() => openDialog('Find anything')}
          tips={() => openDialog('Workspace tips')}
          browseFiles={
            files
              ? () => {
                  setRight(true)
                  requestAnimationFrame(() =>
                    document.querySelector<HTMLButtonElement>('.explorer .tree-open')?.focus(),
                  )
                }
              : undefined
          }
          agents={agents}
          docs={docs}
          request={request}
          onFocus={onFocus}
          leftEdge={leftEdge}
          rightEdge={
            // An open drawer lies over the bar, so the button stays and the tabs do not jump.
            files &&
            (!right || drawer === 'right') && (
              <RailButton title="Show files" label={!compact && 'Files'} click={() => setRight(true)}>
                {compact ? <FolderIcon /> : <SidebarSimpleIcon mirrored />}
              </RailButton>
            )
          }
          renderItem={(item, key, previewPlan, threadCreated) => (
            <Content
              {...content}
              previewPlan={previewPlan}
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
      {files && right && (
        <>
          {grip('right')}
          <FilesSidebar
            docs={docs}
            error={filesError}
            focus={focus}
            open={open}
            close={() => setRight(false)}
            create={() => openDialog('New file')}
          />
        </>
      )}
    </div>
  )
}
