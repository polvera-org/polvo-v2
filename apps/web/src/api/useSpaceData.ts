import { useCallback, useEffect, useRef, useState } from 'react'
import { listenToSpace } from './stream'

/**
 * Loads one part of a space at once, and again when the stream opens and after each event in `kinds`.
 * A failed load keeps the last data and says so in the third value. The fourth loads it once more, when asked.
 * `kinds` and `load` must not change between renders.
 */
export function useSpaceData<T>(
  spaceId: string | null,
  kinds: readonly string[],
  load: (spaceId: string) => Promise<T>,
) {
  const [data, setData] = useState<T | null>(null)
  const [failed, setFailed] = useState(false)
  const again = useRef(() => {})

  useEffect(() => {
    setData(null)
    setFailed(false)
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
        if (stopped) return
        if (next) setData(next)
        setFailed(!next)
      }
      loading = false
    }

    again.current = () => {
      setFailed(false)
      void reload(spaceId)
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
      again.current = () => {}
      unlisten()
    }
  }, [spaceId, kinds, load])

  return [data, setData, failed, useCallback(() => again.current(), [])] as const
}
