import { useContext, useState } from 'react'
import {
  CaretRightIcon,
  ClockCounterClockwiseIcon,
  SidebarSimpleIcon,
  FilePlusIcon,
  MagnifyingGlassIcon,
} from '@phosphor-icons/react'
import { useStored, type Doc, type Item, type Open } from '../../shared/model'
import { BackendContext } from '../backend/BackendProvider'
import { HistoryBody } from '../wiki/WorkspacePanels'
import { RailButton } from './sidebarShared'
import { renderFilesTree } from './filesTreeRender'
import { Button } from '../../ui/Button'

export function FilesSidebar({
  docs,
  error,
  open,
  focus,
  close,
  create,
  search,
}: {
  docs: Doc[]
  error: string | null
  open: Open
  focus: Item | null
  close: () => void
  create: () => void
  search: () => void
}) {
  const [expanded, setExpanded] = useStored('expanded', ['projects', 'wiki'])
  const [history, setHistory] = useState(false)
  const paths = docs.map((d) => d.path)
  const backend = useContext(BackendContext)
  const liveSpaceId = backend.status === 'authed' ? backend.space?.id ?? null : null
  const tree = renderFilesTree({ prefix: '', depth: 0, paths, expanded, setExpanded, focus, open })
  return (
    <aside className="side explorer">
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
      <Button className="side-find" onClick={search}>
        <MagnifyingGlassIcon size={15} />
        Find anything
        <kbd>⌘K</kbd>
      </Button>
      {error && (
        <p className="pv-error" role="alert">
          Could not reload the files. {error}
        </p>
      )}
      <div className="side-scroll">{tree}</div>
      {history && liveSpaceId && <HistoryBody spaceId={liveSpaceId} />}
      <Button className="side-foot" onClick={() => setHistory(!history)} aria-expanded={history}>
        <ClockCounterClockwiseIcon size={16} />
        History
        <span className="spacer" />
        <CaretRightIcon className={history ? 'turned' : ''} />
      </Button>
    </aside>
  )
}
