import { useContext, useState } from 'react'
import {
  CaretRightIcon,
  ClockCounterClockwiseIcon,
  GitBranchIcon,
  SidebarSimpleIcon,
  FilePlusIcon,
} from '@phosphor-icons/react'
import { useStored } from '../../shared/model'
import { LiveBackendContext } from '../chat/LiveChatPane'
import { LiveHistoryBody, LiveWikiSearchBox } from '../wiki/LiveWorkspacePanels'
import { RailButton } from './sidebarShared'
import type { FilesSidebarProps } from './FilesSidebar.types'
import { renderFilesTree } from './filesTreeRender'

export function Files({ docs, open, focus, close, create }: FilesSidebarProps) {
  const [expanded, setExpanded] = useStored('expanded', ['projects', 'projects/Atlas', 'wiki'])
  const [history, setHistory] = useState(false)
  const paths = docs.map((d) => d.path)
  const backend = useContext(LiveBackendContext)
  const liveSpaceId = backend.status === 'authed' ? backend.space?.id ?? null : null
  const tree = renderFilesTree({ prefix: '', depth: 0, paths, expanded, setExpanded, focus, open })
  return (
    <aside className="side explorer">
      <div className="side-head">
        <strong>Files</strong>
        <span className="spacer" />
        <RailButton title="Create file" click={create}>
          <FilePlusIcon />
        </RailButton>
        <RailButton title="Hide files" click={close}>
          <SidebarSimpleIcon mirrored />
        </RailButton>
      </div>
      {liveSpaceId && <LiveWikiSearchBox spaceId={liveSpaceId} open={open} />}
      <div className="side-scroll">{tree}</div>
      {history &&
        (liveSpaceId ? (
          <LiveHistoryBody spaceId={liveSpaceId} />
        ) : (
          <div className="history">
            <b>
              <GitBranchIcon />
              main
            </b>
            <p>Updated launch brief · 3m</p>
            <p>Added brand notes · 22m</p>
            <p>Created Atlas project · 2h</p>
          </div>
        ))}
      <button className="side-foot" onClick={() => setHistory(!history)} aria-expanded={history}>
        <ClockCounterClockwiseIcon size={16} />
        History
        <span className="spacer" />
        <CaretRightIcon className={history ? 'turned' : ''} />
      </button>
    </aside>
  )
}