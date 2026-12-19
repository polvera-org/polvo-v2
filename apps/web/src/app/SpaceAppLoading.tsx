import { SpaceAppDock, SpaceAppHeader, spaceAppShellStyle } from './SpaceAppChrome'
import type { Space } from '../shared/agentSpaces'
import type { SpacePage } from './useSpaceApp'
import type { Modal } from './SpaceDialogs'
import type { RefObject } from 'react'

export function SpaceAppLoading({
  space,
  spaceMenu,
  spaces,
  current,
  page,
  demo,
  live,
  switchSpace,
  toggle,
  go,
  widths,
  message,
}: {
  space: string
  spaceMenu: RefObject<HTMLDivElement | null>
  spaces: Space[]
  current: string
  page: SpacePage
  demo: boolean
  live?: boolean
  switchSpace: (id: string) => void
  toggle: (m: Modal) => void
  go: (page: SpacePage) => void
  widths: { left: number; right: number }
  message: string
}) {
  return (
    <div className="app" style={spaceAppShellStyle(widths)}>
      <SpaceAppDock page={page} go={go} />
      <div className="app-body">
        <SpaceAppHeader
          space={space}
          spaceMenu={spaceMenu}
          spaces={spaces}
          current={current}
          page={page}
          demo={demo}
          switchSpace={switchSpace}
          toggle={toggle}
          live={live}
        />
        <main className="overview">
          <p>{message}</p>
        </main>
      </div>
    </div>
  )
}
