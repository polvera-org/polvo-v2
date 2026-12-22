import { useEffect, type RefObject } from 'react'
import { menuOpen } from '../ui/menuOpen'
import { endsOpen, liftSpeed, swipedSide, type Side } from './swipe'

/** Whether a touch that starts on `target` belongs to something other than the drawers. */
function taken(target: Element, app: Element) {
  if (menuOpen() || document.querySelector('dialog[open], .pw-menu')) return true
  if (target.closest('.md-float')) return true
  // A page that is zoomed in moves with the finger.
  if ((visualViewport?.scale ?? 1) > 1.01) return true
  // The finger places the caret.
  if (target.closest('input, textarea, [contenteditable="true"]')?.contains(document.activeElement)) return true
  for (let el: Element | null = target; el && el !== app; el = el.parentElement) {
    const { touchAction, overflowX } = getComputedStyle(el)
    // Dividers and the graph of the wiki follow the finger themselves.
    if (touchAction === 'none') return true
    if (el.scrollWidth > el.clientWidth && (/auto|scroll/.test(overflowX) || el.matches('input'))) return true
  }
  return false
}

/** Takes a drawer out of the hands of the CSS, from where it is now: that can be halfway a slide. */
function grab(app: Element, side: Side) {
  const panel = app.querySelector<HTMLElement>(side === 'left' ? '.nav' : '.explorer')!
  const backdrop = app.querySelector<HTMLElement>('.drawer-backdrop')!
  const width = panel.offsetWidth
  const shown = 1 - Math.abs(new DOMMatrix(getComputedStyle(panel).transform).m41) / width
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches
  const style = (el: HTMLElement, styles: Record<string, string>) => {
    for (const [name, value] of Object.entries(styles)) el.style.setProperty(name, value)
  }
  return {
    width,
    shown,
    /** Shows this much of the drawer, from 0 to 1. */
    show(part: number) {
      if (still) return
      const held = { transition: 'none', visibility: 'visible', 'will-change': 'transform, opacity' }
      style(panel, { ...held, transform: `translateX(${(side === 'left' ? part - 1 : 1 - part) * 100}%)` })
      style(backdrop, { ...held, opacity: String(part) })
    },
    /** The transitions of the CSS carry it on, to open or to closed. */
    release() {
      const held = { transition: '', visibility: '', 'will-change': '', transform: '', opacity: '' }
      style(panel, held)
      style(backdrop, held)
    },
  }
}

/** Takes a page that covers another one. It follows the finger to the right. */
function grabCover(cover: HTMLElement): ReturnType<typeof grab> {
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches
  return {
    width: cover.offsetWidth,
    shown: 0,
    show(part) {
      if (still) return
      cover.style.transition = 'none'
      cover.style.transform = `translateX(${part * 100}%)`
    },
    release() {
      cover.style.transition = cover.style.transform = ''
    },
  }
}

/**
 * Lets a finger pull the drawers of a phone open and shut. React hears of it once, when the finger lifts, so
 * the focus and the keyboard stay as they are until then.
 *
 * On a page with `data-swipe-back`, a swipe to the right goes back instead of to the menu: the page gets a
 * `swipeback` event.
 */
export function useSwipe(
  ref: RefObject<HTMLElement | null>,
  on: boolean,
  files: boolean,
  drawer: Side | null,
  setDrawer: (side: Side | null) => void,
) {
  useEffect(() => {
    const app = ref.current
    if (!app || !on) return
    /** Lets go of the touch that is followed, and of the drawer it holds. */
    let stop = () => {}

    function start(e: TouchEvent) {
      stop()
      const target = e.target as Element
      const cover = drawer ? null : target.closest<HTMLElement>('[data-swipe-back]')
      if (e.touches.length > 1 || taken(target, app!)) return
      const { clientX: startX, clientY: startY } = e.touches[0]
      const points = [{ x: startX, time: e.timeStamp }]
      let held: (ReturnType<typeof grab> & { side: Side; x: number }) | null = null
      let shown = 0

      function move(e: TouchEvent) {
        const { clientX: x, clientY: y } = e.touches[0]
        points.push({ x, time: e.timeStamp })
        if (!held) {
          const side = swipedSide({ dx: x - startX, dy: y - startY, startX, width: innerWidth, open: drawer, files })
          if (side === 'wait') return
          // The browser scrolls already, or text is being selected.
          if (!side || !e.cancelable || !getSelection()?.isCollapsed) return stop()
          // From here, not from the start of the touch, so that the drawer does not jump.
          held = { ...(cover && side === 'left' ? grabCover(cover) : grab(app!, side)), side, x }
        }
        e.preventDefault()
        const way = held.side === 'left' ? x - held.x : held.x - x
        shown = Math.min(1, Math.max(0, held.shown + way / held.width))
        held.show(shown)
      }

      function end(e: TouchEvent) {
        const side = held?.side
        if (!side) return stop()
        const speed = liftSpeed(points, e.timeStamp)
        const open = endsOpen(shown, side === 'left' ? speed : -speed)
        // Before it lets go, so that the page moves on from where the finger left it.
        if (open && cover) cover.dispatchEvent(new Event('swipeback'))
        stop()
        if (cover) return
        // Files leaves the focus where it is, and the keyboard would stay in front of it.
        if (open && side === 'right') (document.activeElement as HTMLElement | null)?.blur()
        setDrawer(open ? side : null)
      }

      // On the element itself: it gets the rest of the touch even when an answer that arrives replaces it.
      const touch = new AbortController()
      const { signal } = touch
      target.addEventListener('touchmove', move as EventListener, { passive: false, signal })
      target.addEventListener('touchend', end as EventListener, { signal })
      target.addEventListener('touchcancel', () => stop(), { signal })
      stop = () => {
        touch.abort()
        held?.release()
        held = null
      }
    }

    const listeners = new AbortController()
    const { signal } = listeners
    app.addEventListener('touchstart', start, { passive: true, signal })
    // A browser asks when a touch starts whether anything here can hold its scrolling back.
    app.addEventListener('touchmove', () => {}, { passive: false, signal })
    return () => {
      listeners.abort()
      stop()
    }
  }, [ref, on, files, drawer, setDrawer])
}
