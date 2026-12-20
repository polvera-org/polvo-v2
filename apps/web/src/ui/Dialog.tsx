import { useEffect, useRef, type ComponentProps } from 'react'

/** A modal dialog, open while `open` is true. Escape and a click on the backdrop call `close`. */
export function Dialog({ open = true, close, ...props }: ComponentProps<'dialog'> & { close: () => void }) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const dialog = ref.current!
    if (!open) return
    dialog.showModal()
    return () => dialog.close()
  }, [open])
  return (
    <dialog
      ref={ref}
      onCancel={close}
      onClick={(e) => {
        if (e.target === ref.current) close()
      }}
      {...props}
    />
  )
}
