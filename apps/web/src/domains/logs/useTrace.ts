import { useMemo } from 'react'
import { getRunTrace, getThreadSnapshot, mapUnknownError, useSpaceData, type RunTrace } from '../../api'
import { holdsOutsideText } from '../chat/ChatMarkdown'
import { isOver } from './timeline'

const CHANGES = ['run.queued', 'run.started', 'run.finished', 'tool.started', 'tool.finished', 'message.completed']

/** `outside`: what the server says of the turn's chat, which the trace does not. */
type Loaded = RunTrace & { outside: boolean }

/** One turn as a trace, again while something of it can still change. `gone` when it was deleted with its chat. */
export function useTrace(spaceId: string, runId: string) {
  const load = useMemo(() => {
    let last: Loaded | undefined
    /** Whether the turn's chat holds text from outside, once that can no longer change for this turn. */
    let known: boolean | undefined
    return async (space: string): Promise<Loaded | 'gone'> => {
      if (last && isOver(last)) return last
      try {
        const trace = await getRunTrace(space, runId)
        let outside = holdsOutsideText(false, trace.messages) || known
        if (outside === undefined) {
          // After the trace, so that it knows of every message there. If it does not load, nothing remote does.
          const chat = await getThreadSnapshot(space, trace.turn.thread_id).catch(() => null)
          outside = chat ? (chat.outside ?? false) : true
          // A turn that still waits can yet see what another one of its chat brings in before it starts.
          if (chat && (outside || trace.turn.started_at)) known = outside
        }
        return (last = { ...trace, outside })
      } catch (err) {
        if (mapUnknownError(err).code === 'run_not_found') return 'gone'
        throw err
      }
    }
  }, [runId])
  const [trace, , failed, reload] = useSpaceData(spaceId, CHANGES, load)
  return { trace, failed, reload }
}
