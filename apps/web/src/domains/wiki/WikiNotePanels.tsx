import type { Doc, Open } from '../../shared/model'
import { WikiBacklinksPanel } from './WikiBacklinksPanel'
import { WikiRenamePanel } from './WikiRenamePanel'
import './wiki.css'

export function WikiNotePanels({
  spaceId,
  docPath,
  open,
  docs,
  createFile,
}: {
  spaceId: string
  docPath: string
  open: Open
  docs?: Doc[]
  createFile?: (path: string, text?: string) => Promise<unknown>
}) {
  return (
    <>
      <WikiBacklinksPanel
        spaceId={spaceId}
        docPath={docPath}
        open={open}
        docs={docs}
        createFile={createFile}
      />
      <WikiRenamePanel spaceId={spaceId} docPath={docPath} open={open} />
    </>
  )
}
