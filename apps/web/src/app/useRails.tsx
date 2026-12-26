import { useEffect, useState } from 'react'
import { menuOpen } from '../ui/menuOpen'
import { useStored } from '../shared/model'
import type { Side } from './swipe'

/** The button that hid a sidebar goes away with it, so focus moves to the one that brings it back. */
const focusButton = (name: string) =>
  requestAnimationFrame(() => document.querySelector<HTMLElement>(`button[aria-label="${name}"]`)?.focus())

/** Sidebars that push the workspace on a wide window and open over it on a narrow one. */
export function useRails() {
  const [deskLeft, showLeft] = useStored('left', true)
  const [deskRight, showRight] = useStored('right', true)
  const [[width, height], setSize] = useState([innerWidth, innerHeight])
  const [drawer, setDrawer] = useState<Side | null>(null)
  useEffect(() => {
    let last = innerWidth
    const onResize = () => {
      setSize([innerWidth, innerHeight])
      // An on-screen keyboard changes only the height, and must not close the drawer it types in.
      if (innerWidth !== last) setDrawer(null)
      last = innerWidth
    }
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [])

  useEffect(() => {
    if (!drawer) return
    const onKey = (e: KeyboardEvent) => {
      // Escape in an open menu or dialog closes only that.
      if (e.key === 'Escape' && !menuOpen() && !document.querySelector('dialog[open]')) setDrawer(null)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [drawer])

  return {
    compact: width <= 760,
    /** A page with two sidebars has no room for a third column. */
    narrow: width <= 1020,
    // Two stacked chats on a low window leave no room to read either.
    perScreen: height < 600 ? 1 : 2,
    left: width <= 760 ? drawer === 'left' : deskLeft,
    right: width <= 1020 ? drawer === 'right' : deskRight,
    setLeft: (show: boolean) => {
      if (width <= 760) return setDrawer(show ? 'left' : null)
      showLeft(show)
      if (!show) focusButton('Show agents')
    },
    setRight: (show: boolean) => {
      if (width <= 1020) setDrawer(show ? 'right' : null)
      else showRight(show)
      if (!show) focusButton('Show files')
    },
    drawer,
    setDrawer,
  }
}
