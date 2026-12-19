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
          switchSpace={switchSpace}
          toggle={toggle}
        />
        <main className="overview">
          <p>{message}</p>
        </main>
      </div>
    </div>
  )
}
