import { useEffect, useRef, type RefObject } from 'react'
import { CircleNotchIcon } from '@phosphor-icons/react'
import type { OlderMessages as Older } from '../../api/reducer'
import { Button } from '../../ui/Button'

/**
 * The top of a chat that has older messages. They load when the reader gets near it, which is at
 * once if the loaded ones do not fill the screen.
 */
export function OlderMessages({
  older,
  load,
  retry,
  focus,
  scroll,
}: {
  older: Older
  load: () => void
  retry: () => void
  /** What takes the focus of "Try again" while it loads, and after it failed again. */
  focus: RefObject<HTMLButtonElement | null>
  scroll: RefObject<HTMLDivElement | null>
}) {
  const row = useRef<HTMLDivElement>(null)
  const loadNow = useRef(load)
  loadNow.current = load

  // Looks again after each load: the row can still be on screen.
  useEffect(() => {
    if (older !== 'more' || !row.current) return
    const near = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) loadNow.current()
      },
      { root: scroll.current, rootMargin: '300px 0px 0px' },
    )
    near.observe(row.current)
    return () => near.disconnect()
  }, [older, scroll])

  if (older === 'none') return null
  return (
    <div className="pv-older" role="status" ref={row}>
      {older === 'failed' ? (
        <>
          Older messages did not load ·{' '}
          <Button variant="link" ref={focus} onClick={retry}>
            Try again
          </Button>
        </>
      ) : (
        // Empty until they load, so a reader who is not at the top is told nothing.
        older === 'loading' && (
          <>
            <CircleNotchIcon size={14} />
            <span ref={focus} tabIndex={-1}>
              Loading older messages…
            </span>
          </>
        )
      )}
    </div>
  )
}
