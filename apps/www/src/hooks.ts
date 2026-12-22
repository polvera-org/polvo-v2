import { useEffect, useState, useSyncExternalStore, type RefObject } from 'react'

const REDUCED = '(prefers-reduced-motion: reduce)'

function subscribeReduced(change: () => void) {
  const query = window.matchMedia(REDUCED)
  query.addEventListener('change', change)
  return () => query.removeEventListener('change', change)
}

/** True when the visitor asked the system for less motion. The prerendered page assumes not. */
export function useReducedMotion(): boolean {
  return useSyncExternalStore(
    subscribeReduced,
    () => window.matchMedia(REDUCED).matches,
    () => false,
  )
}

/** Whether the element is on screen now, or with `once` whether it ever was. */
export function useInView(ref: RefObject<Element | null>, o: { once?: boolean; margin?: string; threshold?: number } = {}): boolean {
  const { once = false, margin = '0px', threshold = 0 } = o
  const [seen, setSeen] = useState(false)
  useEffect(() => {
    const el = ref.current
    if (!el) return
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) {
          setSeen(true)
          if (once) observer.disconnect()
        } else if (!once) setSeen(false)
      },
      { rootMargin: margin, threshold },
    )
    observer.observe(el)
    return () => observer.disconnect()
  }, [ref, once, margin, threshold])
  return seen
}

/** Whether the tab is the one the visitor is looking at. */
export function usePageVisible(): boolean {
  return useSyncExternalStore(
    (change) => {
      document.addEventListener('visibilitychange', change)
      return () => document.removeEventListener('visibilitychange', change)
    },
    () => document.visibilityState === 'visible',
    () => true,
  )
}
