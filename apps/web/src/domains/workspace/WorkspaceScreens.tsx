import { useEffect, useRef } from 'react'
import type { Item } from '../../shared/model'
import { Button } from '../../ui/Button'
import { leaves, screens, type Tab } from './tree'

/** The second row of tabs on a phone, when a tab has more panes than one screen holds. */
export function WorkspaceScreens({
  tab,
  perScreen,
  label,
  show,
}: {
  tab: Tab
  perScreen: number
  label: (i: Item) => string
  show: (tab: Tab) => void
}) {
  const row = useRef<HTMLDivElement>(null)
  useEffect(() => {
    row.current
      ?.querySelector('[aria-selected="true"]')
      ?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [tab.focus])
  const list = screens(tab, perScreen)
  if (list.length < 2) return null
  const total = leaves(tab.root).length
  return (
    <div
      ref={row}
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
        const first = i * perScreen + 1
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
            <span>{name}</span>
          </Button>
        )
      })}
    </div>
  )
}
