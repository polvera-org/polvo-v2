import { SidebarSimpleIcon, FilePlusIcon } from '@phosphor-icons/react'
import type { Doc, Item, Open } from '../../shared/model'
import { Sidebar } from '../../ui/Sidebar'
import { FolderTree } from './FolderTree'
import { RailButton } from './sidebarShared'
import { SpaceHistoryFoot } from './SpaceHistoryFoot'

export function FilesSidebar({
  docs,
  error,
  open,
  focus,
  close,
  create,
}: {
  docs: Doc[]
  error: string | null
  open: Open
  focus: Item | null
  close: () => void
  create: () => void
}) {
  return (
    <Sidebar name="files" side="right" width={244} className="side explorer">
      <header className="bar">
        <strong>Files</strong>
        <span className="spacer" />
        <RailButton title="Create file" click={create}>
          <FilePlusIcon />
        </RailButton>
        <RailButton title="Hide files" click={close}>
          <SidebarSimpleIcon mirrored />
        </RailButton>
      </header>
      {error && (
        <p className="pv-error" role="alert">
          Could not reload the files. {error}
        </p>
      )}
      <div className="side-scroll">
        <FolderTree prefix="" docs={docs} focus={focus} open={open} />
      </div>
      <SpaceHistoryFoot />
    </Sidebar>
  )
}
