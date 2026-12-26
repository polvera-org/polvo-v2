import {
  BookOpenIcon,
  ChatsIcon,
  GearSixIcon,
  HouseIcon,
  LightningIcon,
  ListChecksIcon,
  MagnifyingGlassIcon,
} from '@phosphor-icons/react'
import { Avatar } from '../shared/Avatar'
import { team } from '../shared/model'
import { Button } from '../ui/Button'

const pages = [
  ['Overview', HouseIcon],
  ['Workspace', ChatsIcon],
  ['Tasks', ListChecksIcon],
  ['Wiki', BookOpenIcon],
  ['Automations', LightningIcon],
  ['Settings', GearSixIcon],
] as const
export type Page = (typeof pages)[number][0]

type Props = { page: Page; go: (page: Page) => void; search: () => void }

/** The dock of a phone: the same buttons at the bottom, under the thumb. */
export function PhoneNav({ page, go, search }: Props) {
  return (
    <nav className="phone-nav" aria-label="Pages">
      <Button onClick={search} aria-label="Search">
        <MagnifyingGlassIcon size={25} />
      </Button>
      {pages.map(([name, Icon]) => (
        <Button
          key={name}
          onClick={() => go(name)}
          aria-label={name}
          aria-current={page === name ? 'page' : undefined}
        >
          <Icon size={25} weight={page === name ? 'fill' : 'regular'} />
        </Button>
      ))}
    </nav>
  )
}

/** The strip at the left of a wide window. */
export function AppDock({ page, go, search }: Props) {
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
      {pages.map(([name, Icon]) => (
        <Button
          key={name}
          onClick={() => go(name)}
          aria-label={name}
          aria-current={page === name ? 'page' : undefined}
        >
          <Icon size={21} weight={page === name ? 'fill' : 'regular'} />
          <span>{name}</span>
        </Button>
      ))}
    </nav>
  )
}
