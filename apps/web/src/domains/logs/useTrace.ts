import { useMemo } from 'react'
import { getRunTrace, getThreadSnapshot, mapUnknownError, useSpaceData, type RunTrace } from '../../api'
import { isOver } from './timeline'

const CHANGES = ['run.queued', 'run.started', 'run.finished', 'tool.started', 'tool.finished', 'message.completed']

/** `outside`: what the server says of the turn's chat, which the trace does not. */
type Loaded = RunTrace & { outside: boolean }

/** One turn as a trace, again while something of it can still change. `gone` when it was deleted with its chat. */
export function useTrace(spaceId: string, runId: string) {
  const load = useMemo(() => {
    let last: Loaded | undefined
    return async (space: string): Promise<Loaded | 'gone'> => {
      if (last && isOver(last)) return last
      try {
        const trace = await getRunTrace(space, runId)
        // After the trace, so that it knows of every message there. If it does not load, nothing remote does.
        const chat = await getThreadSnapshot(space, trace.turn.thread_id).catch(() => null)
        return (last = { ...trace, outside: chat ? (chat.outside ?? false) : true })
      } catch (err) {
        if (mapUnknownError(err).code === 'run_not_found') return 'gone'
        throw err
      }
    }
  }, [runId])
  const [trace, , failed, reload] = useSpaceData(spaceId, CHANGES, load)
  return { trace, failed, reload }
}
