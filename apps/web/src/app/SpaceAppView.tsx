import { ModelContext, type Account } from '../domains/credentials/Models'
import { resolveDefaultModel } from '../domains/credentials/modelCatalog'
import { SpaceDialogs } from './SpaceDialogs'
import {
  SpaceAppDock,
  SpaceAppHeader,
  SpaceAppPages,
  spaceAppShellStyle,
} from './SpaceAppChrome'
import { SpaceAppWorkspaceShell } from './SpaceAppWorkspaceShell'
import type { SpaceAppViewProps } from './SpaceAppView.types'
import { spaceAppViewSettingsProps } from './spaceAppViewSettingsProps'
import { SpaceAppLoading } from './SpaceAppLoading'
import { spaceAppWorkspaceShellProps } from './spaceAppWorkspaceShellProps'

export function SpaceAppView({
  app,
  accounts,
  setAccounts,
  spaces,
  current,
  demo,
  switchSpace,
  rename,
  theme,
  changeTheme,
}: SpaceAppViewProps) {
  const settingsProps = spaceAppViewSettingsProps(app, rename, theme, changeTheme, current, setAccounts)
  if (app.live && !app.agents.length) {
    return (
      <SpaceAppLoading
        space={app.space || 'Space'}
        spaceMenu={app.spaceMenu}
        spaces={spaces}
        current={current}
        page={app.page}
        demo={demo}
        live={app.live}
        switchSpace={switchSpace}
        toggle={app.toggle}
        go={app.go}
        widths={app.widths}
        message={app.loadError ?? (app.loading ? 'Loading space…' : 'No agents in this space.')}
      />
    )
  }
  return (
    <ModelContext.Provider
      value={{
        accounts,
        defaultModel: app.live ? resolveDefaultModel(app.defaultModel.model, accounts) : app.defaultModel,
        live: app.live,
      }}
    >
      <div className="app" style={spaceAppShellStyle(app.widths)}>
        <SpaceAppDock page={app.page} go={app.go} />
        <div className="app-body">
          <SpaceAppHeader
            space={app.space}
            spaceMenu={app.spaceMenu}
            spaces={spaces}
            current={current}
            page={app.page}
            demo={demo}
            switchSpace={switchSpace}
            toggle={app.toggle}
            live={app.live}
          />
          <SpaceAppPages
            page={app.page}
            agents={app.agents}
            open={app.open}
            space={app.space}
            fee={app.fee}
            demo={demo}
            workspaceShell={<SpaceAppWorkspaceShell {...spaceAppWorkspaceShellProps(app)} />}
            settingsProps={settingsProps}
          />
        </div>
        <SpaceDialogs
          dialog={app.dialog}
          modal={app.modal}
          toggle={app.toggle}
          submit={app.submit}
          value={app.value}
          type={app.type}
          hits={app.hits}
          open={app.open}
          duplicateSpace={app.duplicateSpace}
          clean={app.clean}
          validPath={app.validPath}
          path={app.path}
          live={app.live}
          rootPath={app.rootPath}
          setRootPath={app.setRootPath}
        />
      </div>
    </ModelContext.Provider>
  )
}

export type { SpaceAppViewProps }