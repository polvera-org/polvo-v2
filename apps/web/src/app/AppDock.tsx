import { GearSixIcon, HouseIcon, MagnifyingGlassIcon } from '@phosphor-icons/react'
import { Avatar } from '../shared/Avatar'
import { team } from '../shared/model'
import { TeamFolderIcon } from './TeamFolderIcon'
import { Button } from '../ui/Button'

export type Page = 'Overview' | 'Workspace' | 'Settings'

const pages = [
  ['Overview', HouseIcon],
  ['Workspace', TeamFolderIcon],
  ['Settings', GearSixIcon],
] as const

export function AppDock({
  page,
  go,
  search,
}: {
  page: Page
  go: (page: Page) => void
  search: () => void
}) {
  return (
    <nav className="dock" aria-label="Main">
      <div className="brand">
        <Avatar agent={team[0]} size={26} />
      </div>
      <Button onClick={search} title="Search (⌘K)" aria-label="Search">
        <MagnifyingGlassIcon size={21} />
      </Button>
      {pages.map(([name, Icon]) => (
        <Button
          key={name}
          onClick={() => go(name)}
          title={name}
          aria-label={name}
          aria-current={page === name ? 'page' : undefined}
        >
          <Icon size={21} weight={page === name ? 'fill' : 'regular'} />
        </Button>
      ))}
    </nav>
  )
}
