import type { RunOutcome } from '../../api'
import { WorkPlanIndicator } from '../plans/WorkPlanIndicator'
import { stateOf } from './words'

/** How a turn stands, in a word. */
export function TurnState({ turn }: { turn: { outcome?: RunOutcome; started_at?: string } }) {
  const { word, tone } = stateOf(turn)
  return (
    <span className="logs-state" data-tone={tone}>
      {tone === 'working' && <WorkPlanIndicator state="Running" />}
      {word}
    </span>
  )
}
