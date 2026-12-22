import { useId, useRef, useState, type ComponentProps, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { Button } from './Button'

export type MenuItem = {
  name: string
  icon: ReactNode
  run: () => void
  disabled?: boolean
  pressed?: boolean
}

/** A button that opens a list of actions. */
export function Menu({ label, items, ...button }: ComponentProps<typeof Button> & { label: string; items: MenuItem[] }) {
  const id = useId()
  const menu = useRef<HTMLDivElement>(null)
  const [open, setOpen] = useState(false)
  return (
    <>
      <Button
        variant="tool"
        aria-label={label}
        {...button}
        data-open={open || undefined}
        popoverTarget={id}
        onClick={(event) => {
          const { top, right, bottom } = event.currentTarget.getBoundingClientRect()
          // The part of the page that the keyboard of a phone leaves in sight.
          const { offsetTop = 0, height = innerHeight } = window.visualViewport ?? {}
          const [above, below] = [top - offsetTop - 9, offsetTop + height - bottom - 9]
          const up = below < items.length * 46 + 6 && above > below
          Object.assign(menu.current!.style, {
            left: `${Math.max(6, Math.min(right - 192, innerWidth - 198))}px`,
            top: up ? 'auto' : `${bottom + 3}px`,
            bottom: up ? `${innerHeight - top + 3}px` : 'auto',
            maxHeight: `${up ? above : below}px`,
          })
        }}
      />
      {createPortal(
        <div
          ref={menu}
          id={id}
          popover="auto"
          className="menu"
          aria-label={label}
          // What was selected stays selected, and the keyboard of a phone stays open.
          onMouseDown={(event) => event.preventDefault()}
          onToggle={(event) => setOpen(event.newState === 'open')}
        >
          {items.map(({ name, icon, run, disabled, pressed }) => (
            <Button
              key={name}
              disabled={disabled}
              aria-pressed={pressed}
              onClick={() => {
                menu.current?.hidePopover()
                run()
              }}
            >
              {icon}
              <span>{name}</span>
            </Button>
          ))}
        </div>,
        document.body,
      )}
    </>
  )
}
