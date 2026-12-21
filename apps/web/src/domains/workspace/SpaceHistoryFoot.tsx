import { useContext, useState } from 'react'
import { CaretRightIcon, ClockCounterClockwiseIcon } from '@phosphor-icons/react'
import { BackendContext } from '../backend/BackendProvider'
import { HistoryBody } from '../wiki/WorkspacePanels'
import { Button } from '../../ui/Button'

/** The foot of a file list, which shows the last commits of the space. */
export function SpaceHistoryFoot() {
  const [history, setHistory] = useState(false)
  const backend = useContext(BackendContext)
  const liveSpaceId = backend.status === 'authed' ? backend.space?.id ?? null : null
  return (
    <>
      {history && liveSpaceId && <HistoryBody spaceId={liveSpaceId} />}
      <Button className="side-foot" onClick={() => setHistory(!history)} aria-expanded={history}>
        <ClockCounterClockwiseIcon size={16} />
        History
        <span className="spacer" />
        <CaretRightIcon className={history ? 'turned' : ''} />
      </Button>
    </>
  )
}
