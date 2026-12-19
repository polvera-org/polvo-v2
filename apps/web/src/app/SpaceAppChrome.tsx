import type { CSSProperties, ReactNode, RefObject } from 'react'
import {
  CaretDownIcon,
  CheckIcon,
  PlusIcon,
  CubeIcon,
  GearSixIcon,
  MagnifyingGlassIcon,
  SidebarSimpleIcon,
  HouseIcon,
  QuestionIcon,
} from '@phosphor-icons/react'
import { Avatar } from '../shared/Avatar'
import { team, type Agent, type Doc, type Item } from '../shared/model'
import { Settings, type Section, type Theme } from '../domains/settings/Settings'
import { type Account } from '../domains/credentials/Models'
import { type Service } from '../domains/credentials/Credentials'
import { RailButton } from '../domains/workspace/Sidebars'
export { SpaceAppWorkspaceShell } from './SpaceAppWorkspaceShell'
export type { SpaceAppWorkspaceShellProps } from './SpaceAppWorkspaceShell.types'
import { Overview } from '../domains/overview/Overview'
import { type Space } from '../shared/agentSpaces'
import { type Modal } from './SpaceDialogs'
import { TeamFolderIcon } from './TeamFolderIcon'
import type { SpacePage } from './useSpaceApp'

export function SpaceAppDock({ page, go }: { page: SpacePage; go: (page: SpacePage) => void }) {
  return (
    <nav className="dock" aria-label="Main">
      <div className="brand">
        <Avatar agent={team[0]} size={38} />
      </div>
      {(['Overview', 'Workspace', 'Settings'] as const).map((name, index) => {
        const Icon = [HouseIcon, TeamFolderIcon, GearSixIcon][index]
        return (
          <button
            key={name}
            onClick={() => go(name)}
            title={name}
            aria-label={name}
            aria-current={page === name ? 'page' : undefined}
          >
            <Icon size={23} weight={page === name ? 'fill' : 'regular'} />
          </button>
        )
      })}
    </nav>
  )
}

export function SpaceAppHeader({
  space,
  spaceMenu,
  spaces,
  current,
  page,
  demo,
  switchSpace,
  toggle,
  live,
}: {
  space: string
  spaceMenu: RefObject<HTMLDivElement | null>
  spaces: Space[]
  current: string
  page: SpacePage
  demo: boolean
  switchSpace: (id: string) => void
  toggle: (m: Modal) => void
  live?: boolean
}) {
  return (
    <header className="app-top">
      <button className="space-name" title="Switch space" popoverTarget="space-menu">
        <CubeIcon size={19} weight="duotone" />
        <strong>{space}</strong>
        <CaretDownIcon size={12} />
      </button>
      <div ref={spaceMenu} id="space-menu" popover="auto" className="space-menu">
        <strong>Spaces</strong>
        {spaces.map((s) => (
          <button
            key={s.id}
            aria-current={s.id === current}
            onClick={() => {
              spaceMenu.current?.hidePopover()
              switchSpace(s.id)
            }}
          >
            <CubeIcon size={17} />
            <span>{s.name}</span>
            {s.id === current && <CheckIcon size={15} />}
          </button>
        ))}
        <button
          onClick={() => {
            spaceMenu.current?.hidePopover()
            toggle('Add space')
          }}
        >
          <PlusIcon size={17} />
          Add space
        </button>
      </div>
      <span className="slash">/</span>
      <span className="page-name">{page}</span>
      <span className="spacer" />
      {(demo || !live) && (
        <span className="demo-label">{demo ? 'Demo space' : 'Local preview'}</span>
      )}
      <button className="find" onClick={() => toggle('Find anything')} aria-label="Search workspace">
        <MagnifyingGlassIcon size={16} /> <span>Search</span>
        <kbd>⌘ K</kbd>
      </button>
      <RailButton title="Workspace tips" click={() => toggle('Workspace tips')}>
        <QuestionIcon size={20} />
      </RailButton>
    </header>
  )
}

export function SpaceAppSettingsPage({
  agents,
  makeMain,
  memberships,
  deleteAgent,
  update,
  space,
  rename,
  theme,
  changeTheme,
  section,
  choose,
  selected,
  select,
  current,
  files,
  setFiles,
  save,
  createFile,
  open,
  services,
  setServices,
  setAccounts,
  setDefaultModel,
  toggle,
}: {
  agents: Agent[]
  makeMain: (id: string) => void
  memberships: ReturnType<typeof import('../shared/agentSpaces').useAgentSpaces>['memberships']
  deleteAgent: (id: string) => void
  update: (a: Agent, access?: string[]) => void | Promise<void>
  space: string
  rename: (name: string) => void
  theme: Theme
  changeTheme: (theme: Theme) => void
  section: Section
  choose: (s: Section) => void
  selected: string
  select: (id: string) => void
  current: string
  files: Doc[]
  setFiles: (f: Doc[]) => void
  save?: (path: string, text: string) => unknown
  createFile?: (path: string, text?: string) => Promise<unknown>
  open: (item: Item) => void
  services: Service[]
  setServices: (s: Service[]) => void
  setAccounts: (a: Account[]) => void
  setDefaultModel: (m: import('../domains/credentials/Models').Selection) => void
  toggle: (m: Modal) => void
}) {
  return (
    <Settings
      {...{
        agents,
        makeMain,
        memberships,
        deleteAgent,
        update,
        space,
        rename,
        theme,
        changeTheme,
        section,
        choose,
        selected,
        select,
        current,
        files,
        setFiles,
        save,
        createFile,
        open,
        services,
        setServices,
        setAccounts,
        setDefaultModel,
      }}
      create={() => toggle('New agent')}
    />
  )
}

export function SpaceAppPages({
  page,
  agents,
  open,
  space,
  fee,
  demo,
  settingsProps,
  workspaceShell,
}: {
  page: SpacePage
  agents: Agent[]
  open: (item: Item) => void
  space: string
  fee: number
  demo: boolean
  settingsProps: Parameters<typeof SpaceAppSettingsPage>[0]
  workspaceShell: ReactNode
}) {
  return (
    <>
      {workspaceShell}
      {page === 'Overview' && <Overview agents={agents} open={open} space={space} fee={fee} demo={demo} />}
      {page === 'Settings' && <SpaceAppSettingsPage {...settingsProps} />}
    </>
  )
}

export function spaceAppShellStyle(widths: { left: number; right: number }): CSSProperties {
  return { '--left': widths.left + 'px', '--right': widths.right + 'px' } as CSSProperties
}