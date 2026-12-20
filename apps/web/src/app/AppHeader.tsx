import { useEffect, useRef } from 'react'
import {
  CaretDownIcon,
  CheckIcon,
  CubeIcon,
  MagnifyingGlassIcon,
  PlusIcon,
  QuestionIcon,
} from '@phosphor-icons/react'
import { RailButton } from '../domains/workspace/sidebarShared'
import type { Space } from '../shared/model'
import type { Page } from './AppDock'
import type { Modal } from './SpaceDialog'
import { Button } from '../ui/Button'

export function AppHeader({
  space,
  spaces,
  current,
  page,
  switchSpace,
  openDialog,
}: {
  space: string
  spaces: Space[]
  current: string
  page: Page
  switchSpace: (id: string) => void
  openDialog: (modal: Modal) => void
}) {
  const menu = useRef<HTMLDivElement>(null)
  useEffect(() => {
    function keys(e: KeyboardEvent) {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        menu.current?.hidePopover()
        openDialog('Find anything')
      }
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [openDialog])
  return (
    <header className="app-top">
      <Button className="space-name" title="Switch space" popoverTarget="space-menu">
        <CubeIcon size={19} weight="duotone" />
        <strong>{space}</strong>
        <CaretDownIcon size={12} />
      </Button>
      <div ref={menu} id="space-menu" popover="auto" className="space-menu">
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
      <span className="slash">/</span>
      <span className="page-name">{page}</span>
      <span className="spacer" />
      <Button className="find" onClick={() => openDialog('Find anything')} aria-label="Search workspace">
        <MagnifyingGlassIcon size={16} /> <span>Search</span>
        <kbd>⌘ K</kbd>
      </Button>
      <RailButton title="Workspace tips" click={() => openDialog('Workspace tips')}>
        <QuestionIcon size={20} />
      </RailButton>
    </header>
  )
}
