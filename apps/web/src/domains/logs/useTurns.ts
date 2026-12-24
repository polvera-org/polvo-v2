import { useCallback, useMemo, useRef, useState } from 'react'
import { getActivity, useSpaceData } from '../../api'

const CHANGES = ['run.queued', 'run.started', 'run.finished']
/** How many turns show at first, and how many more each time. */
const STEP = 100
/** The activity is asked for by time: as many days back as it takes, and then all of it. */
const DAYS_BACK = [7, 90]

/** The newest turns of a space, newest first, and more of them when asked. */
export function useTurns(spaceId: string) {
  const wanted = useRef(STEP)
  const [asked, setAsked] = useState(STEP)
  const load = useMemo(() => {
    let reach = 0
    return async (space: string) => {
      for (;;) {
        const days = DAYS_BACK.at(reach)
        const since = days ? new Date(Date.now() - days * 86_400_000) : new Date(0)
        const count = wanted.current
        const { turns } = await getActivity(space, since)
        if (turns.length > count || !days)
          return { turns: turns.reverse().slice(0, count), more: turns.length > count, count }
        reach++
      }
    }
  }, [])
  const [loaded, , failed, reload] = useSpaceData(spaceId, CHANGES, load)
  const showOlder = useCallback(() => {
    wanted.current += STEP
    setAsked(wanted.current)
    reload()
  }, [reload])
  return {
    /** Null until they came. */
    turns: loaded?.turns ?? null,
    more: loaded?.more ?? false,
    loadingOlder: !!loaded && asked > loaded.count,
    failed,
    reload,
    showOlder,
  }
}
