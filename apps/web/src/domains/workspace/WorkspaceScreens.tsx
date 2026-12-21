import type { ReactNode } from 'react'
import type { Item } from '../../shared/model'
import { Button } from '../../ui/Button'
import { leaves, screens, type Tab } from './tree'

/** The second row of tabs on a phone, when a tab has more panes than one screen holds. */
export function WorkspaceScreens({
  tab,
  label,
  icon,
  show,
}: {
  tab: Tab
  label: (i: Item) => string
  icon: (i: Item) => ReactNode
  show: (tab: Tab) => void
}) {
  const list = screens(tab)
  if (list.length < 2) return null
  const total = leaves(tab.root).length
  return (
    <div
      className="pw-screens"
      role="tablist"
      aria-label="Panes of this tab"
      onKeyDown={(e) => {
        const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
        if (!step) return
        e.preventDefault()
        const buttons = Array.from(e.currentTarget.querySelectorAll('button'))
        const next = buttons.at((buttons.indexOf(e.target as HTMLButtonElement) + step) % buttons.length)
        next?.focus()
        next?.click()
      }}
    >
      {list.map((panes, i) => {
        const selected = panes.some((p) => p.id === tab.focus)
        const name = panes.map((p) => label(p.item)).join(' + ')
        const first = i * 2 + 1
        const range = panes.length > 1 ? `Panes ${first}–${first + 1}` : `Pane ${first}`
        return (
          <Button
            key={panes[0].id}
            className="pw-screen"
            role="tab"
            aria-selected={selected}
            aria-label={`${range} of ${total}: ${name}`}
            title={name}
            tabIndex={selected ? 0 : -1}
            onClick={() => show({ ...tab, focus: panes[0].id })}
          >
            {list.length > 2 ? panes.map((p) => <span key={p.id}>{icon(p.item)}</span>) : <span>{name}</span>}
          </Button>
        )
      })}
    </div>
  )
}
