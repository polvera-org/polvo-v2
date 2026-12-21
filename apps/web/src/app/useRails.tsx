import { useEffect, useState, type CSSProperties, type PointerEvent } from 'react'
import { useStored } from '../shared/model'

type Side = 'left' | 'right'
const defaultWidths = { left: 226, right: 244 }

/** Sidebars that push the workspace on a wide window and open over it on a narrow one. */
export function useRails() {
  const [deskLeft, showLeft] = useStored('left', true)
  const [deskRight, showRight] = useStored('right', true)
  const [widths, setWidths] = useStored('widths', defaultWidths)
  const [width, setWidth] = useState(innerWidth)
  const [drawer, setDrawer] = useState<Side | null>(null)
  useEffect(() => {
    const onResize = () => {
      setWidth(innerWidth)
      setDrawer(null)
    }
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [])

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
    left: width <= 760 ? drawer === 'left' : deskLeft,
    right: width <= 1020 ? drawer === 'right' : deskRight,
    setLeft: (show: boolean) => (width <= 760 ? setDrawer(show ? 'left' : null) : showLeft(show)),
    setRight: (show: boolean) => (width <= 1020 ? setDrawer(show ? 'right' : null) : showRight(show)),
    drawer,
    setDrawer,
    grip,
    style: { '--left': widths.left + 'px', '--right': widths.right + 'px' } as CSSProperties,
  }
}
