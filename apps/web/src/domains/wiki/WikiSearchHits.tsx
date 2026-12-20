import type { KeyboardEvent } from 'react'
import type { WikiSearchHit } from '../../api'
import type { Open } from '../../shared/model'
import { Button } from '../../ui/Button'

export function WikiSearchHits({ hits, open }: { hits: WikiSearchHit[]; open: Open }) {
  if (hits.length === 0) return null
  return (
    <div className="pv-wiki-search-hits">
      {hits.map((hit) => (
        <Button
          key={hit.path}
          className="pv-wiki-hit"
          onClick={(e) => open({ kind: 'file', id: hit.path }, e.shiftKey)}
          onKeyDown={(e) => moveHitFocus(e)}
        >
          <strong>
            {hit.title}
            {hit.heading ? ` › ${hit.heading}` : ''}
          </strong>
          <span>{hit.snippet}</span>
        </Button>
      ))}
    </div>
  )
}

function moveHitFocus(e: KeyboardEvent<HTMLButtonElement>) {
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
  e.preventDefault()
  const buttons = Array.from(
    e.currentTarget.parentElement?.querySelectorAll<HTMLButtonElement>('.pv-wiki-hit') ?? [],
  )
  const index = buttons.indexOf(e.currentTarget)
  const next = e.key === 'ArrowDown' ? buttons[index + 1] : buttons[index - 1]
  next?.focus()
}

export function focusFirstWikiHit(root: HTMLElement | null) {
  root?.querySelector<HTMLButtonElement>('.pv-wiki-hit')?.focus()
}
