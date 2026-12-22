import { useLayoutEffect, useRef, type ComponentProps } from 'react'
import './editorTools.css'

type Props = ComponentProps<'div'> & {
  /** What it stands beside. It is out of sight when there is nothing. */
  at: () => DOMRect | null
  /** The text of the editor. The sheet stays in the part of the screen where the text scrolls. */
  text: HTMLElement
  prefer?: 'above' | 'below'
}

const edge = 6
const gap = 8

/**
 * A small sheet beside the text of the editor. It is a popover, so it shows above a dialog and no pane cuts it. It
 * stays in the DOM of the editor, because a dialog makes everything outside it dead.
 */
export function Float({ at, text, prefer = 'above', className = '', ...props }: Props) {
  const ref = useRef<HTMLDivElement>(null)
  const place = () => {
    const { style, offsetWidth, offsetHeight } = ref.current!
    const target = at()
    const room = roomOf(text)
    const shown = !!target && target.bottom >= room.top && target.top <= room.bottom
    style.visibility = shown ? '' : 'hidden'
    if (!shown) return
    const above = target.top - gap - offsetHeight
    const below = target.bottom + gap
    const fits = { above: above >= room.top + edge, below: below + offsetHeight <= room.bottom - edge }
    const side = fits[prefer] ? prefer : fits.above ? 'above' : fits.below ? 'below' : null
    // Beside a selection higher than the pane there is no room: over it, at the top.
    const top = side === 'above' ? above : side === 'below' ? below : room.top + edge
    style.maxWidth = `${room.right - room.left - 2 * edge}px`
    style.top = `${top}px`
    style.left = `${Math.max(room.left + edge, Math.min(target.left, room.right - edge - offsetWidth))}px`
  }
  const latest = useRef(place)
  latest.current = place

  useLayoutEffect(() => {
    ref.current!.showPopover()
    // Only now can it take the focus. Still in the same tap, or the keyboard of a phone closes.
    ref.current!.querySelector<HTMLElement>('[data-autofocus]')?.focus({ preventScroll: true })
    const again = () => latest.current()
    const listeners = new AbortController()
    const { signal } = listeners
    document.addEventListener('scroll', again, { capture: true, passive: true, signal })
    window.addEventListener('resize', again, { signal })
    window.visualViewport?.addEventListener('resize', again, { signal })
    window.visualViewport?.addEventListener('scroll', again, { signal })
    const size = new ResizeObserver(again)
    size.observe(ref.current!)
    return () => {
      listeners.abort()
      size.disconnect()
    }
  }, [])
  useLayoutEffect(place)

  return <div {...props} ref={ref} popover="manual" className={`md-float ${className}`} />
}

/** The part of the screen in which the text scrolls and that no keyboard covers. */
function roomOf(text: HTMLElement) {
  const { offsetTop = 0, offsetLeft = 0, width = innerWidth, height = innerHeight } = window.visualViewport ?? {}
  let scroller: HTMLElement | null = text
  while (scroller && !/auto|scroll/.test(getComputedStyle(scroller).overflowY)) scroller = scroller.parentElement
  const pane = (scroller ?? document.documentElement).getBoundingClientRect()
  return {
    top: Math.max(offsetTop, scroller ? pane.top : 0),
    left: Math.max(offsetLeft, pane.left),
    right: Math.min(offsetLeft + width, pane.right),
    bottom: Math.min(offsetTop + height, scroller ? pane.bottom : innerHeight),
  }
}
