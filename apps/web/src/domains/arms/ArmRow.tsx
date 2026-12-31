import { DesktopIcon } from '@phosphor-icons/react'
import type { Arm } from '../../api'
import { Button } from '../../ui/Button'
import { ArmUpdate } from './ArmUpdate'
import { STATES } from './arms'
import { Workbenches } from './Workbenches'

export function ArmRow({
  arm,
  spaceId,
  remove,
  asked,
}: {
  arm: Arm
  spaceId: string
  remove: () => void
  /** The hub took the owner's wish to update this arm. */
  asked: () => void
}) {
  const { words, dot } = STATES[arm.state]
  const joined = new Date(arm.joined_at).toLocaleDateString('en-US', { day: 'numeric', month: 'short', year: 'numeric' })
  return (
    <li className="pref-row" id={`arm-${arm.id}`} tabIndex={-1}>
      <DesktopIcon size={20} />
      <span className="pref-copy">
        <strong>{arm.name}</strong>
        <span className={`arm-state ${dot}`}>{words}</span>
        {arm.workbenches === 'ready' && <small>Ready for workbenches</small>}
        {typeof arm.workbenches === 'object' && <small className="arm-missing">{arm.workbenches.missing}</small>}
        {arm.update && (
          <small>
            That computer runs {arm.update.arm_version ? `Polvo ${arm.update.arm_version}` : 'an older Polvo'} and the hub
            runs Polvo {arm.update.hub_version}.
          </small>
        )}
        <small>Joined {joined}</small>
      </span>
      <Button variant="quiet" aria-label={`Remove ${arm.name}`} onClick={remove}>
        Remove
      </Button>
      <ArmUpdate arm={arm} asked={asked} />
      <Workbenches arm={arm} spaceId={spaceId} />
    </li>
  )
}
