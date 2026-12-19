import { useEffect, useRef, useState, type PointerEvent } from 'react'
import { useStored, type Item } from '../shared/model'
import { type Section } from '../domains/settings/Settings'
import type { SpacePage, SpaceRequest } from './useSpaceApp'
import { type Modal } from './SpaceDialogs'

export function useSpaceAppShell(
  mainId: string,
  initialPage: SpacePage = 'Workspace',
  initialSection: Section = 'Space',
) {
  const spaceMenu = useRef<HTMLDivElement>(null)
  const [page, setPage] = useState<SpacePage>(initialPage)
  const [section, choose] = useState<Section>(initialSection)
  const [selected, select] = useState(mainId)
  const [focus, onFocus] = useState<Item | null>(null)
  const [request, send] = useState<SpaceRequest | null>(null)
  const [modal, toggle] = useState<Modal>(null)
  const [value, type] = useState('')
  const [rootPath, setRootPath] = useState('')
  const [deskLeft, showLeft] = useStored('left', true)
  const [deskRight, showRight] = useStored('right', true)
  const [width, setWidth] = useState(innerWidth)
  const [drawer, setDrawer] = useState<'left' | 'right' | null>(null)
  const [widths, setWidths] = useStored('widths', { left: 226, right: 244 })
  const dialog = useRef<HTMLDialogElement>(null)

  useEffect(() => {
    const resize = () => {
      setWidth(innerWidth)
      setDrawer(null)
    }
    window.addEventListener('resize', resize)
    return () => window.removeEventListener('resize', resize)
  }, [])

  const left = width <= 760 ? drawer === 'left' : deskLeft
  const right = width <= 1020 ? drawer === 'right' : deskRight
  const setLeft = (show: boolean) => (width <= 760 ? setDrawer(show ? 'left' : null) : showLeft(show))
  const setRight = (show: boolean) =>
    width <= 1020 ? setDrawer(show ? 'right' : null) : showRight(show)

  function resize(e: PointerEvent<HTMLDivElement>, side: 'left' | 'right') {
    e.currentTarget.setPointerCapture(e.pointerId)
    const x = e.clientX,
      start = widths[side]
    e.currentTarget.onpointermove = (ev) =>
      setWidths((w) => ({
        ...w,
        [side]: Math.max(
          184,
          Math.min(innerWidth * 0.3, 360, start + (ev.clientX - x) * (side === 'left' ? 1 : -1)),
        ),
      }))
    e.currentTarget.onlostpointercapture = () => {
      ;(e.target as HTMLElement).onpointermove = null
    }
  }

  return {
    spaceMenu,
    page,
    setPage,
    section,
    choose,
    selected,
    select,
    focus,
    onFocus,
    request,
    send,
    modal,
    toggle,
    value,
    type,
    rootPath,
    setRootPath,
    left,
    right,
    setLeft,
    setRight,
    drawer,
    setDrawer,
    widths,
    setWidths,
    resize,
    dialog,
    width,
  }
}