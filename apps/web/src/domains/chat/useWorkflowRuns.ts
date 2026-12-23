import { useMemo } from 'react'
import { listWorkflowRuns, useSpaceData, type WorkflowRun } from '../../api'
import { useListedThreads } from '../backend/useListedThreads'

const NONE: WorkflowRun[] = []
// A step is running before its turn is queued: the turn brings the step's chat.
const CHANGES = ['workflows.changed', 'run.queued']

/** The workflow runs that a chat started, and how each step stands now. */
export function useWorkflowRuns(spaceId: string, threadId: string): WorkflowRun[] {
  const load = useMemo(() => (space: string) => listWorkflowRuns(space, threadId), [threadId])
  const [loaded] = useSpaceData(spaceId, CHANGES, load)
  const runs = loaded ?? NONE
  // A step's chat is new: the space does not list it yet.
  const chats = useMemo(() => runs.flatMap((run) => run.steps.flatMap((step) => step.thread_id ?? [])), [runs])
  useListedThreads(chats)
  return runs
}
