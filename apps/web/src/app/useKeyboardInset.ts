import { useEffect } from 'react'

/**
 * Keeps the app in the part of the screen that a phone's keyboard leaves free. iOS does not make the page
 * smaller for the keyboard: it slides the whole page up, and the header with it. So while the keyboard is
 * open, `--view-top` and `--view-height` say what is in sight, and the app takes exactly that place.
 */
export function useKeyboardInset() {
  useEffect(() => {
    const view = window.visualViewport
    if (!view) return
    const { style } = document.documentElement
    const place = () => {
      // Pinch zoom also makes the visible part smaller. Less than 120px is the browser's own bars.
      const open = view.scale < 1.01 && innerHeight - view.height > 120
      if (open) {
        style.setProperty('--view-top', `${view.offsetTop}px`)
        style.setProperty('--view-height', `${view.height}px`)
      } else {
        // iOS can report a small offset after the keyboard has gone, so nothing of it is kept.
        style.removeProperty('--view-top')
        style.removeProperty('--view-height')
      }
    }
    view.addEventListener('resize', place)
    view.addEventListener('scroll', place)
    return () => {
      view.removeEventListener('resize', place)
      view.removeEventListener('scroll', place)
    }
  }, [])
}
