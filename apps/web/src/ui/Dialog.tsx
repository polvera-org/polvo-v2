import { useLayoutEffect, useRef, type ComponentProps } from 'react'

/**
 * A modal dialog, open while `open` is true. Escape and a click on the backdrop call `close`.
 * Without `close` it stays open. The click must start and end on the backdrop: a drag out of a field keeps the dialog open.
 */
export function Dialog({ open = true, close, ...props }: ComponentProps<'dialog'> & { close?: () => void }) {
  const ref = useRef<HTMLDialogElement>(null)
  // Whether the last press started and ended on the backdrop. A drag's click lands on the dialog too.
  const press = useRef({ down: false, up: false })
  // It closes before React removes it, so the focus goes back to where it was.
  useLayoutEffect(() => {
    const dialog = ref.current!
    if (!open) return
    dialog.showModal()
    return () => dialog.close()
  }, [open])
  return (
    <dialog
      ref={ref}
      // Chrome lets a page refuse only the first Escape. Safari does not know `closedby`.
      closedby={close ? undefined : 'none'}
      onCancel={(e) => (close ? close() : e.preventDefault())}
      onPointerDown={(e) => {
        press.current = { down: e.target === ref.current, up: false }
      }}
      onPointerUp={(e) => {
        press.current.up = e.target === ref.current
      }}
      onClick={(e) => {
        if (e.target === ref.current && press.current.down && press.current.up) close?.()
      }}
      {...props}
    />
  )
}
