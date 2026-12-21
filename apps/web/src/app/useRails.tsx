import { useEffect, useState, type CSSProperties, type PointerEvent } from 'react'
import { useStored } from '../shared/model'

type Side = 'left' | 'right'
const defaultWidths = { left: 226, right: 244 }

/** The button that hid a sidebar goes away with it, so focus moves to the one that brings it back. */
const focusButton = (name: string) =>
  requestAnimationFrame(() => document.querySelector<HTMLElement>(`button[aria-label="${name}"]`)?.focus())

/** Sidebars that push the workspace on a wide window and open over it on a narrow one. */
export function useRails() {
  const [deskLeft, showLeft] = useStored('left', true)
  const [deskRight, showRight] = useStored('right', true)
  const [widths, setWidths] = useStored('widths', defaultWidths)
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
      if (e.key === 'Escape' && !document.querySelector(':popover-open, dialog[open]')) setDrawer(null)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [drawer])

  function resize(e: PointerEvent<HTMLDivElement>, side: Side) {
    const grip = e.currentTarget
    grip.setPointerCapture(e.pointerId)
    const x = e.clientX,
      start = widths[side]
    grip.onpointermove = (ev) =>
      setWidths((w) => ({
        ...w,
        [side]: Math.max(
          184,
          Math.min(innerWidth * 0.3, 360, start + (ev.clientX - x) * (side === 'left' ? 1 : -1)),
        ),
      }))
    grip.onlostpointercapture = () => {
      grip.onpointermove = null
    }
  }
  const grip = (side: Side) => (
    <div
      className={`side-grip ${side}`}
      onPointerDown={(e) => resize(e, side)}
      onDoubleClick={() => setWidths({ ...widths, [side]: defaultWidths[side] })}
    />
  )

  return {
    compact: width <= 760,
    // Two stacked chats on a low window leave no room to read either.
    perScreen: height < 600 ? 1 : 2,
    left: width <= 760 ? drawer === 'left' : deskLeft,
    right: width <= 1020 ? drawer === 'right' : deskRight,
    setLeft: (show: boolean) => {
      if (width <= 760) return setDrawer(show ? 'left' : null)
      showLeft(show)
      if (!show) focusButton('Show sidebar')
    },
    setRight: (show: boolean) => {
      if (width <= 1020) setDrawer(show ? 'right' : null)
      else showRight(show)
      if (!show) focusButton('Show files')
    },
    drawer,
    setDrawer,
    grip,
    style: { '--left': widths.left + 'px', '--right': widths.right + 'px' } as CSSProperties,
  }
}
