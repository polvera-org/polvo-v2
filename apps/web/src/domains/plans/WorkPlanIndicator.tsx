import { CheckIcon } from '@phosphor-icons/react'
import type { State } from './flow'

export function WorkPlanIndicator({ state }: { state: State }) {
  if (state === 'Done') return <CheckIcon size={13} weight="bold" color="#20ab69" />
  if (state === 'Running')
    return (
      <span className="agent-status" data-status="working">
        <i />
        <i />
        <i />
      </span>
    )
  return <i className="flow-dot" />
}