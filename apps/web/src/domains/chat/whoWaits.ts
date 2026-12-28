import type { GivenTask, RunRecord, WorkflowRun } from '../../api/types'

/**
 * Who waits for what the running turn says, so that stopping it takes that from them: the chat
 * that gave it its task, or a workflow, whose step then fails or is retried. Nobody, in a turn of the owner.
 */
export function whoWaits(
  turn: RunRecord | undefined,
  /** The workflow runs of the turn's chat. */
  workflows: WorkflowRun[],
  threadId: string,
): GivenTask | { workflow_step: true; from_thread_id?: undefined } | undefined {
  if (!turn || turn.status === 'cancelling') return
  if (turn.task) return turn.task
  // A step with `chat: origin` has no agent of its own, and runs as a turn of this chat.
  const step = (run: WorkflowRun) =>
    run.steps.some((s) => s.state === 'running' && s.thread_id === threadId && !s.agent_id)
  if (workflows.some(step)) return { workflow_step: true }
}
