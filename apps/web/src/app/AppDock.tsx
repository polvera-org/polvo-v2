import {
  BookOpenIcon,
  ChatsCircleIcon,
  FolderIcon,
  GearSixIcon,
  HouseIcon,
  MagnifyingGlassIcon,
  SparkleIcon,
  type Icon,
} from '@phosphor-icons/react'
import { Avatar } from '../shared/Avatar'
import type { LayoutMode } from '../api'
import { team } from '../shared/model'
import { TeamFolderIcon } from './TeamFolderIcon'
import { Button } from '../ui/Button'

export type Page = 'Overview' | 'Workspace' | 'Skills' | 'Projects' | 'Wiki' | 'Settings'

type Entry = readonly [page: Page, label: string, icon: Icon | typeof TeamFolderIcon]

const pages: Record<LayoutMode, Entry[]> = {
  technical: [
    ['Overview', 'Overview', HouseIcon],
    ['Workspace', 'Workspace', TeamFolderIcon],
    ['Wiki', 'Wiki', BookOpenIcon],
    ['Settings', 'Settings', GearSixIcon],
  ],
  friendly: [
    ['Overview', 'Overview', HouseIcon],
    ['Workspace', 'Chats', ChatsCircleIcon],
    ['Skills', 'Skills', SparkleIcon],
    ['Projects', 'Projects', FolderIcon],
    ['Wiki', 'Wiki', BookOpenIcon],
    ['Settings', 'Settings', GearSixIcon],
  ],
}

export const pageLabel = (layout: LayoutMode, page: Page) =>
  pages[layout].find(([p]) => p === page)?.[1] ?? page

export function AppDock({
  layout,
  page,
  go,
  search,
}: {
  layout: LayoutMode
  page: Page
  go: (page: Page) => void
  search: () => void
}) {
  return (
    <nav className="dock" aria-label="Main">
      <div className="brand">
        <Avatar agent={team[0]} size={26} />
      </div>
      <Button onClick={search} aria-label="Search">
        <MagnifyingGlassIcon size={21} />
        <span>
          Search <kbd>⌘K</kbd>
        </span>
      </Button>
      {pages[layout].map(([name, label, Icon]) => (
        <Button
          key={name}
          onClick={() => go(name)}
          aria-label={label}
          aria-current={page === name ? 'page' : undefined}
        >
          <Icon size={21} weight={page === name ? 'fill' : 'regular'} />
          <span>{label}</span>
        </Button>
      ))}
    </nav>
  )
}
