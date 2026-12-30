import { useCallback, useEffect, useState } from 'react'
import { listWorkbenches, removeWorkbench, useSpaceData, type Arm, type Workbench } from '../../api'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import { ConfirmRemoval } from '../extensions/ConfirmRemoval'
import { When } from '../extensions/When'
import { ARMS_CHANGED } from './arms'

/**
 * The workbenches that all spaces have on an online arm. Each arm answers for itself, so a slow one holds
 * up only its own row. `spaceId` is the open space, whose stream says when to look again.
 */
export function Workbenches({ arm, spaceId }: { arm: Arm; spaceId: string }) {
  const load = useCallback(() => listWorkbenches(arm.id), [arm.id])
  const [listed, setListed, failed, reload] = useSpaceData(spaceId, ARMS_CHANGED, load)
  const [removing, setRemoving] = useState<Workbench>()
  const [removed, setRemoved] = useState(false)

  // For when the button that had the focus is gone.
  const focusArm = useCallback(() => document.getElementById(`arm-${arm.id}`)?.focus(), [arm.id])
  useEffect(() => {
    if (!removed || removing) return
    focusArm()
    setRemoved(false)
  }, [removed, removing, focusArm])

  return (
    <div className="arm-workbenches">
      {failed ? (
        <WorkbenchesFailed
          reload={() => {
            focusArm()
            reload()
          }}
        />
      ) : listed ? (
        <WorkbenchList workbenches={listed.workbenches} remove={setRemoving} />
      ) : (
        <div className="bones" aria-hidden>
          <Bone width={150} at={0.2} />
        </div>
      )}
      {removing && (
        <ConfirmRemoval
          title={`Remove ${removing.name}?`}
          action="Remove"
          close={() => setRemoving(undefined)}
          remove={async () => {
            await removeWorkbench(arm.id, removing)
            setListed((now) => now && { ...now, workbenches: now.workbenches.filter((one) => !same(one, removing)) })
            setRemoved(true)
          }}
        >
          The workbench <b>{removing.name}</b> of {removing.space_name} goes away with all its files and whatever runs
          in it, also when an agent still uses it. Files that were not copied out of it are lost.
        </ConfirmRemoval>
      )}
    </div>
  )
}

const same = (a: Workbench, b: Workbench) => a.space_id === b.space_id && a.name === b.name

function WorkbenchesFailed({ reload }: { reload: () => void }) {
  return (
    <div className="workbenches-failed" role="status">
      <small>The workbenches did not load.</small>
      <Button variant="quiet" onClick={reload}>
        Try again
      </Button>
    </div>
  )
}

export function WorkbenchList({
  workbenches,
  remove,
}: {
  workbenches: Workbench[]
  remove: (workbench: Workbench) => void
}) {
  if (!workbenches.length) return <small>No workbenches now.</small>
  return (
    <ul aria-label="Workbenches">
      {workbenches.map((workbench) => (
        <li key={`${workbench.space_id}/${workbench.name}`}>
          <span className="pref-copy">
            <strong>{workbench.name}</strong>
            <small>
              {workbench.space_name} · Opened {workbench.opened_by && `by ${workbench.opened_by}, `}
              <When at={workbench.opened_at} />
            </small>
          </span>
          <Button
            variant="quiet"
            aria-label={`Remove workbench ${workbench.name} of ${workbench.space_name}`}
            onClick={() => remove(workbench)}
          >
            Remove
          </Button>
        </li>
      ))}
    </ul>
  )
}
