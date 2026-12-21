import type { ComponentProps, CSSProperties, KeyboardEvent, PointerEvent } from 'react'
import { useStored } from '../shared/model'

type Limits = {
  /** What it holds. Names its edge, and the width that this browser remembers for each space. */
  name: string
  /** Where it sits. Its other edge can be dragged. */
  side?: 'left' | 'right'
  /** The width at first, and again after a double click on the edge. */
  width: number
  min?: number
  max?: number
  /** The most it takes of the window, from 0 to 1. */
  share?: number
  as?: 'aside' | 'nav' | 'section'
}

/** A column at the side of a view, which people can resize. */
export function Sidebar({
  name,
  side = 'left',
  width: initial,
  min = 184,
  max = 400,
  share = 0.3,
  as: Tag = 'aside',
  className = '',
  children,
  ...props
}: Limits & ComponentProps<'aside'>) {
  const [width, setWidth] = useStored(`width-${name}`, initial)
  const outward = side === 'left' ? 1 : -1
  const resize = (next: number) =>
    setWidth(Math.round(Math.max(min, Math.min(next, max, innerWidth * share))))
  // A small window can show less than the stored width, so a change starts from what is on screen.
  const shown = (edge: HTMLElement) => edge.parentElement!.getBoundingClientRect().width

  function drag(e: PointerEvent<HTMLDivElement>) {
    e.preventDefault()
    const edge = e.currentTarget
    edge.setPointerCapture(e.pointerId)
    const offset = shown(edge) - e.clientX * outward
    edge.onpointermove = (move) => resize(offset + move.clientX * outward)
    edge.onlostpointercapture = () => {
      edge.onpointermove = null
    }
  }
  function step(e: KeyboardEvent<HTMLDivElement>) {
    const by = { ArrowLeft: -16, ArrowRight: 16 }[e.key]
    if (!by) return
    e.preventDefault()
    resize(shown(e.currentTarget) + by * outward)
  }

  return (
    <Tag
      {...props}
      className={`sidebar ${side} ${className}`}
      style={{ '--sidebar': `min(${width}px, ${share * 100}vw)` } as CSSProperties}
    >
      <div
        className="sidebar-edge"
        role="separator"
        aria-label={`Resize ${name}`}
        aria-orientation="vertical"
        aria-valuenow={width}
        aria-valuemin={min}
        aria-valuemax={max}
        tabIndex={0}
        onPointerDown={drag}
        onKeyDown={step}
        onDoubleClick={() => setWidth(initial)}
      />
      {children}
    </Tag>
  )
}
