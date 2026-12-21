import { useEffect, useState } from 'react'
import { listenToSpace } from './stream'

/**
 * Loads one part of a space at once, and again when the stream opens and after each event in `kinds`.
 * A failed load keeps the last data. `kinds` and `load` must not change between renders.
 */
export function useSpaceData<T>(
  spaceId: string | null,
  kinds: readonly string[],
  load: (spaceId: string) => Promise<T>,
) {
  const [data, setData] = useState<T | null>(null)

  useEffect(() => {
    setData(null)
    if (!spaceId) return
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
        if (next && !stopped) setData(next)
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

  return [data, setData] as const
}
