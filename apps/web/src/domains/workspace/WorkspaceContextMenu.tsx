import type { RefObject } from 'react'
import type { Choice } from './tree'
import { Button } from '../../ui/Button'

export function WorkspaceContextMenu({
  menu,
  popup,
  show,
}: {
  menu: { choices: Choice[]; trigger: HTMLElement } | null
  popup: RefObject<HTMLDivElement | null>
  show: (value: null) => void
}) {
  if (!menu) return null
  return (
    <div
      className="pw-menu"
      ref={popup}
      role="menu"
      aria-label="Workspace actions"
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault()
          e.stopPropagation()
          show(null)
          menu.trigger.focus()
          return
        }
        const buttons = Array.from(e.currentTarget.querySelectorAll('button')),
          i = buttons.indexOf(document.activeElement as HTMLButtonElement),
          n = buttons.length
        const next = (
          { ArrowDown: (i + 1) % n, ArrowUp: (i + n - 1) % n, Home: 0, End: n - 1 } as Record<string, number>
        )[e.key]
        if (next !== undefined) {
          e.preventDefault()
          buttons[next]?.focus()
        }
      }}
    >
      {menu.choices.map(([text, run], i) => (
        <Button
          role="menuitem"
          key={i}
          onClick={() => {
            show(null)
            menu.trigger.focus()
            run()
          }}
        >
          {text}
        </Button>
      ))}
    </div>
  )
}