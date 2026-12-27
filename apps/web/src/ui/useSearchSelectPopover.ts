import { useLayoutEffect, type RefObject } from 'react'

export function useSearchSelectPopover(
  open: boolean,
  button: RefObject<HTMLButtonElement | null>,
  panel: RefObject<HTMLDivElement | null>,
  search: RefObject<HTMLInputElement | null>,
  setOpen: (open: boolean) => void,
  index: number,
  query: string,
) {
  useLayoutEffect(() => {
    if (!open) return
    const menu = panel.current!,
      anchor = button.current!,
      viewport = window.visualViewport
    function position() {
      const box = anchor.getBoundingClientRect(),
        edge = 8
      const top = viewport?.offsetTop ?? 0,
        bottom = top + (viewport?.height ?? innerHeight)
      const width = Math.min(Math.max(box.width, 300), innerWidth - edge * 2)
      const above = box.top - top - 6,
        below = bottom - box.bottom - 6
      const up = below < 300 && above > below
      const height = Math.min(
        352,
        Math.max(0, bottom - top - 2 * edge),
        Math.max(160, up ? above : below) - edge,
      )
      Object.assign(menu.style, {
        width: `${width}px`,
        maxHeight: `${height}px`,
        left: `${Math.max(edge, Math.min(box.left, innerWidth - width - edge))}px`,
        top: up ? 'auto' : `${Math.max(top + edge, Math.min(box.bottom + 6, bottom - height - edge))}px`,
        bottom: up
          ? `${innerHeight - Math.min(bottom - edge, Math.max(box.top - 6, top + height + edge))}px`
          : 'auto',
      })
    }
    position()
    menu.showPopover()
    search.current?.focus({ preventScroll: true })
    const outside = (e: Event) => {
      const target = e.target as Element
      if (menu.contains(target) || anchor.contains(target)) return
      // A press on a button closes at its click. Closing takes the focus, and a phone's message box would fold
      // under the finger before the button got the tap.
      const pressed = e.type === 'pointerdown' && target.closest('button')
      if (!pressed) setOpen(false)
      // A disabled one gets no click, and its press alone would take the focus.
      else if (pressed.disabled) e.preventDefault()
    }
    const onScroll = (e: Event) => {
      if (!menu.contains(e.target as Node)) position()
    }
    document.addEventListener('pointerdown', outside, true)
    document.addEventListener('click', outside, true)
    document.addEventListener('focusin', outside, true)
    window.addEventListener('resize', position)
    document.addEventListener('scroll', onScroll, true)
    viewport?.addEventListener('resize', position)
    viewport?.addEventListener('scroll', position)
    return () => {
      menu.hidePopover()
      document.removeEventListener('pointerdown', outside, true)
      document.removeEventListener('click', outside, true)
      document.removeEventListener('focusin', outside, true)
      window.removeEventListener('resize', position)
      document.removeEventListener('scroll', onScroll, true)
      viewport?.removeEventListener('resize', position)
      viewport?.removeEventListener('scroll', position)
    }
  }, [open, button, panel, search, setOpen])

  useLayoutEffect(() => {
    if (open) panel.current?.querySelector('[data-highlight=true]')?.scrollIntoView({ block: 'nearest' })
  }, [open, index, query, panel])
}