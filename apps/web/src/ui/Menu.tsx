import { useEffect, useId, useRef, useState, type ComponentProps, type ReactNode } from 'react'
import { Button } from './Button'

export type MenuItem = {
  name: string
  icon: ReactNode
  run: () => void
  disabled?: boolean
  pressed?: boolean
}

/** A button that opens a list of actions, on a line with its `align` edge. */
export function Menu({ label, items, align = 'right', ...button }: ComponentProps<typeof Button> & { label: string; items: MenuItem[]; align?: 'left' | 'right' }) {
  const id = useId()
  const menu = useRef<HTMLDivElement>(null)
  const byKey = useRef(false)
  const [open, setOpen] = useState(false)
  // After a click with the mouse the focus can still be elsewhere, such as in a text.
  useEffect(() => {
    if (!open) return
    const move = (event: KeyboardEvent) => {
      const step = { ArrowDown: 1, ArrowUp: -1 }[event.key]
      // React hears of it a moment later that the menu has closed.
      if (!step || !menu.current!.matches(':popover-open')) return
      event.preventDefault()
      event.stopPropagation()
      const items = [...menu.current!.querySelectorAll<HTMLElement>('button:enabled')]
      const at = Math.max(items.indexOf(document.activeElement as HTMLElement), step < 0 ? 0 : -1)
      items.at((at + step) % items.length)?.focus()
    }
    document.addEventListener('keydown', move, true)
    return () => document.removeEventListener('keydown', move, true)
  }, [open])
  return (
    <>
      <Button
        variant="tool"
        aria-label={label}
        {...button}
        data-open={open || undefined}
        popoverTarget={id}
        onClick={(event) => {
          byKey.current = !event.detail
          const { top, left, right, bottom } = event.currentTarget.getBoundingClientRect()
          // The part of the page that the keyboard of a phone leaves in sight.
          const { offsetTop = 0, height = innerHeight } = window.visualViewport ?? {}
          const [above, below] = [top - offsetTop - 9, offsetTop + height - bottom - 9]
          const up = below < items.length * 46 + 6 && above > below
          Object.assign(menu.current!.style, {
            left: `${Math.max(6, Math.min(align === 'left' ? left : right - 192, innerWidth - 198))}px`,
            top: up ? 'auto' : `${bottom + 3}px`,
            bottom: up ? `${innerHeight - top + 3}px` : 'auto',
            maxHeight: `${up ? above : below}px`,
          })
          requestAnimationFrame(() => menu.current?.querySelector('[aria-pressed=true]')?.scrollIntoView({ block: 'nearest' }))
        }}
      />
      <div
        ref={menu}
        id={id}
        popover="auto"
        className="menu"
        aria-label={label}
        // What was selected stays selected, and the keyboard of a phone stays open.
        onMouseDown={(event) => event.preventDefault()}
        onToggle={(event) => {
          setOpen(event.newState === 'open')
          if (event.newState !== 'open' || !byKey.current) return
          event.currentTarget.querySelector<HTMLElement>('button:enabled')?.focus()
        }}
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
      </div>
    </>
  )
}
