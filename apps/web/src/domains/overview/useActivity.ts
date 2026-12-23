import { useCallback } from 'react'
import { dismissRun, getActivity, useSpaceData } from '../../api'
import { firstDay } from './days'

const CHANGES = ['run.queued', 'run.started', 'run.finished', 'tasks.changed']
const load = (spaceId: string) => getActivity(spaceId, firstDay(Date.now()))

/** The turns and the changes of tasks of the last 14 days. */
export function useActivity(spaceId: string) {
  const [activity, setActivity, failed] = useSpaceData(spaceId, CHANGES, load)
  /** Stores that the owner has seen how a turn ended. It fails when the server did not store it. */
  const dismiss = useCallback(
    async (runId: string) => {
      await dismissRun(spaceId, runId)
      setActivity(
        (now) =>
          now && { ...now, turns: now.turns.map((turn) => (turn.run_id === runId ? { ...turn, handled: true } : turn)) },
      )
    },
    [spaceId, setActivity],
  )
  return { activity, activityFailed: failed && !activity, dismiss }
}
