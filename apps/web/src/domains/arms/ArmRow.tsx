import { DesktopIcon } from '@phosphor-icons/react'
import type { Arm } from '../../api'
import { Button } from '../../ui/Button'
import { STATES } from './arms'

export function ArmRow({ arm, remove }: { arm: Arm; remove: () => void }) {
  const { words, dot } = STATES[arm.state]
  const joined = new Date(arm.joined_at).toLocaleDateString('en-US', { day: 'numeric', month: 'short', year: 'numeric' })
  return (
    <li className="pref-row" id={`arm-${arm.id}`} tabIndex={-1}>
      <DesktopIcon size={20} />
      <span className="pref-copy">
        <strong>{arm.name}</strong>
        <span className={`arm-state ${dot}`}>{words}</span>
        <small>
          {arm.state === 'needs_update' && 'Update Polvo on that computer. '}
          Joined {joined}
        </small>
      </span>
      <Button variant="quiet" aria-label={`Remove ${arm.name}`} onClick={remove}>
        Remove
      </Button>
    </li>
  )
}
