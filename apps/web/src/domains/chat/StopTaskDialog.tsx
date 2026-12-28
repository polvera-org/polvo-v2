import { useEffect, useRef } from 'react'
import { Sheet } from '../../shared/Preferences'
import { Button } from '../../ui/Button'

/** Asks before Stop or Send now stops a turn that somebody else waits for. */
export function StopTaskDialog({
  agentName,
  giverName,
  workflowStep,
  sends,
  stop,
  close,
}: {
  /** The agent at work in this chat. */
  agentName: string
  /** Who gave it the task. Unknown when that chat is gone. */
  giverName?: string
  /** The turn is a step of a workflow. */
  workflowStep: boolean
  /** Send now asks: what waits is sent once the turn is stopped. */
  sends: boolean
  stop: () => void
  close: () => void
}) {
  const keep = useRef<HTMLButtonElement>(null)
  // Enter keeps the agent at work. After the dialog is open: the effects of what is in it run first.
  useEffect(() => keep.current?.focus(), [])
  return (
    <Sheet title={workflowStep ? 'Stop this step?' : 'Stop this task?'} close={close}>
      <div className="stack">
        <p>
          {workflowStep
            ? `${agentName} is working on a step of a workflow. ${
                sends ? 'Sending now stops it, and the step fails' : 'Stopping it now fails the step,'
              } unless the workflow retries it.`
            : `${agentName} is working on a task from ${giverName ?? 'another chat'}. ${
                sends ? 'Sending now stops it, and' : 'Stopping it now means'
              } ${giverName ?? 'that chat'} will not get the result.`}
        </p>
        <footer className="pref-actions">
          <Button variant="quiet" ref={keep} onClick={close}>
            {sends ? 'Keep waiting' : 'Keep working'}
          </Button>
          <Button variant="danger" onClick={stop}>
            {sends ? 'Stop and send' : 'Stop'}
          </Button>
        </footer>
      </div>
    </Sheet>
  )
}
