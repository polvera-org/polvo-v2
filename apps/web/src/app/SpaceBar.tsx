import { useId, useRef, type ReactNode } from 'react'
import { CaretDownIcon, CheckIcon, CubeIcon, MagnifyingGlassIcon, PlusIcon } from '@phosphor-icons/react'
import type { Space } from '../shared/model'
import type { Modal } from './SpaceDialog'
import { Button } from '../ui/Button'

/** A header row with the space switcher and search: the head of the sidebar, and of a page without tabs. */
export function SpaceBar({
  space,
  spaces,
  current,
  switchSpace,
  openDialog,
  lead,
  trail,
}: {
  space: string
  spaces: Space[]
  current: string
  switchSpace: (id: string) => void
  openDialog: (modal: Modal) => void
  lead?: ReactNode
  trail?: ReactNode
}) {
  const id = useId()
  const menu = useRef<HTMLDivElement>(null)
  return (
    <header className="bar">
      {lead}
      <Button
        className="space-name"
        title="Switch space"
        popoverTarget={id}
        onClick={(event) => {
          const rect = event.currentTarget.getBoundingClientRect()
          const popup = menu.current!
          popup.style.left = `${Math.min(rect.left, innerWidth - 266)}px`
          popup.style.top = `${rect.bottom + 3}px`
        }}
      >
        <CubeIcon size={17} weight="duotone" />
        <strong title={space}>{space}</strong>
        <CaretDownIcon size={12} />
      </Button>
      <div ref={menu} id={id} popover="auto" className="space-menu">
        <strong>Spaces</strong>
        {spaces.map((s) => (
          <Button
            key={s.id}
            aria-current={s.id === current}
            onClick={() => {
              menu.current?.hidePopover()
              switchSpace(s.id)
            }}
          >
            <CubeIcon size={17} />
            <span>{s.name}</span>
            {s.id === current && <CheckIcon size={15} />}
          </Button>
        ))}
        <Button
          onClick={() => {
            menu.current?.hidePopover()
            openDialog('Add space')
          }}
        >
          <PlusIcon size={17} />
          Add space
        </Button>
      </div>
      <span className="spacer" />
      <Button
        variant="tool"
        aria-label="Search workspace"
        title="Search (⌘K)"
        onClick={() => openDialog('Find anything')}
      >
        <MagnifyingGlassIcon />
      </Button>
      {trail}
    </header>
  )
}
