import { useEffect, useState } from 'react'
import { listenToSpace } from './stream'

/** What each `load` answered last for each space. */
const answers = new WeakMap<object, Map<string, unknown>>()

/**
 * Loads one part of a space at once, and again when the stream opens and after each event in `kinds`.
 * Until then it gives the last answer of this tab, so a page that opens again does not start empty.
 * A failed load keeps the last data and says so in the third value. `kinds` and `load` must not change between renders.
 */
export function useSpaceData<T>(
  spaceId: string | null,
  kinds: readonly string[],
  load: (spaceId: string) => Promise<T>,
) {
  const last = () => ((spaceId && answers.get(load)?.get(spaceId)) as T | undefined) ?? null
  const [data, setData] = useState(last)
  const [failed, setFailed] = useState(false)

  useEffect(() => {
    setData(last)
    setFailed(false)
    if (!spaceId) return
    if (!answers.has(load)) answers.set(load, new Map())
    let stopped = false
    let loading = false
    let changed = false

    async function reload(id: string) {
      changed = true
      if (loading) return
      loading = true
      while (changed && !stopped) {
        changed = false
        const next = await load(id).catch(() => null)
        if (stopped) return
        if (next) {
          setData(next)
          answers.get(load)!.set(id, next)
        }
        setFailed(!next)
      }
      loading = false
    }

    // The stream can take long to open, or never do.
    void reload(spaceId)
    const unlisten = listenToSpace(spaceId, {
      open: () => void reload(spaceId),
      event: (event) => {
        if (kinds.includes(event.kind)) void reload(spaceId)
      },
    })
    return () => {
      stopped = true
      unlisten()
    }
  }, [spaceId, kinds, load])

  return [data, setData, failed] as const
}
