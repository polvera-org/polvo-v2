import { GearSixIcon, HouseIcon } from '@phosphor-icons/react'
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

export function AppDock({ page, go }: { page: Page; go: (page: Page) => void }) {
  return (
    <nav className="dock" aria-label="Main">
      <div className="brand">
        <Avatar agent={team[0]} size={28} />
      </div>
      {pages.map(([name, Icon]) => (
        <Button
          key={name}
          onClick={() => go(name)}
          title={name}
          aria-label={name}
          aria-current={page === name ? 'page' : undefined}
        >
          <Icon size={23} weight={page === name ? 'fill' : 'regular'} />
        </Button>
      ))}
    </nav>
  )
}
