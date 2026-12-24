import { useState } from 'react'
import { ArrowsSplitIcon } from '@phosphor-icons/react'
import { mapUnknownError, retryWorkflowStep, stopWorkflowRun } from '../../api'
import type { WorkflowRun, WorkflowStep } from '../../api/types'
import { Button } from '../../ui/Button'
import { StepRow, type StepState, type Team } from './Delegations'

/** How a step reads. A teammate's step that runs but has no chat yet waits for a place in the space. */
const stateOf = (step: WorkflowStep): StepState =>
  step.state === 'running' && step.type === 'agent_turn' && !step.thread_id ? 'Waiting' : STATES[step.state]

/** What a step is, and why it skipped itself. */
const titleOf = (step: WorkflowStep) => {
  const title = step.title ?? (step.type === 'condition' ? 'Condition' : step.type)
  return step.skip_reason ? `${title} · ${step.skip_reason}` : title
}

const STATES: Record<WorkflowStep['state'], StepState> = {
  waiting: 'Waiting',
  running: 'Working',
  done: 'Done',
  failed: 'Failed',
  skipped: 'Skipped',
  cancelled: 'Stopped',
}

/** The workflow runs that a turn of this chat started: one card for each, one row for each step. */
export function WorkflowCards({ runs, team, spaceId }: { runs: WorkflowRun[]; team: Team; spaceId: string }) {
  return runs.map((run) => <WorkflowCard key={run.id} run={run} team={team} spaceId={spaceId} />)
}

function WorkflowCard({ run, team, spaceId }: { run: WorkflowRun; team: Team; spaceId: string }) {
  // A request of this card that has not answered yet. The card itself changes with `workflows.changed`.
  const [asking, setAsking] = useState(false)
  const [error, setError] = useState('')
  const ask = (request: () => Promise<unknown>) => {
    setAsking(true)
    setError('')
    request()
      .catch((err) => setError(mapUnknownError(err).message))
      .finally(() => setAsking(false))
  }
  const finished = run.steps.filter((step) => step.state === 'done' || step.state === 'skipped').length
  const how = run.stopping
    ? ' · stopping…'
    : run.state === 'failed'
      ? ' · failed'
      : run.state === 'cancelled'
        ? ' · stopped'
        : ''
  return (
    <div className="pv-delegation" aria-label={`Workflow ${run.name}`} data-state={run.state}>
      <div className="pv-workflow-head">
        <ArrowsSplitIcon size={20} />
        <span className="pv-delegation-copy">
          <strong>{run.name}</strong>
          <span className="pv-delegation-title">
            {finished} of {run.steps.length} done{how}
          </span>
        </span>
        {run.state === 'running' && (
          <Button
            variant="quiet"
            className="pv-delegation-open"
            disabled={asking}
            onClick={() => ask(() => stopWorkflowRun(spaceId, run.id))}
          >
            Stop
          </Button>
        )}
      </div>
      {run.steps.map((step) => (
        <StepRow
          key={step.id}
          team={team}
          agentId={step.agent_id}
          name={step.id}
          title={titleOf(step)}
          state={stateOf(step)}
          threadId={step.thread_id}
        >
          {/* Only once the stop has returned: until then the step is still being stopped. */}
          {(step.state === 'failed' || step.state === 'cancelled') && !run.stopping && (
            <Button
              variant="quiet"
              className="pv-delegation-open"
              disabled={asking}
              onClick={() => ask(() => retryWorkflowStep(spaceId, run.id, step.id))}
            >
              Retry
            </Button>
          )}
        </StepRow>
      ))}
      {error && (
        <div className="pv-error" role="alert">
          {error}
        </div>
      )}
    </div>
  )
}
