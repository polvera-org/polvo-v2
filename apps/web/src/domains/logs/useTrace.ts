import { useMemo } from 'react'
import { getRunTrace, mapUnknownError, useSpaceData, type RunTrace } from '../../api'
import { isOver } from './timeline'

const CHANGES = ['run.queued', 'run.started', 'run.finished', 'tool.started', 'tool.finished', 'message.completed']

/** One turn as a trace, again while something of it can still change. `gone` when it was deleted with its chat. */
export function useTrace(spaceId: string, runId: string) {
  const load = useMemo(() => {
    let last: RunTrace | undefined
    return async (space: string): Promise<RunTrace | 'gone'> => {
      if (last && isOver(last)) return last
      try {
        return (last = await getRunTrace(space, runId))
      } catch (err) {
        if (mapUnknownError(err).code === 'run_not_found') return 'gone'
        throw err
      }
    }
  }, [runId])
  const [trace, , failed, reload] = useSpaceData(spaceId, CHANGES, load)
  return { trace, failed, reload }
}
