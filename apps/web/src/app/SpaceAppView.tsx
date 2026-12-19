import { ModelContext, type Account } from '../domains/credentials/Models'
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
  return (
    <ModelContext.Provider value={{ accounts, defaultModel: app.defaultModel }}>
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
          />
          <SpaceAppPages
            page={app.page}
            agents={app.agents}
            open={app.open}
            space={app.space}
            fee={app.fee}
            demo={demo}
            workspaceShell={
              <SpaceAppWorkspaceShell
                hidden={app.page !== 'Workspace'}
                drawer={app.drawer}
                setDrawer={app.setDrawer}
                left={app.left}
                setLeft={app.setLeft}
                right={app.right}
                setRight={app.setRight}
                widths={app.widths}
                setWidths={app.setWidths}
                resize={app.resize}
                agents={app.agents}
                chats={app.chats}
                open={app.open}
                focus={app.focus}
                toggle={app.toggle}
                select={app.select}
                choose={app.choose}
                go={app.go}
                width={app.width}
                docs={app.docs}
                request={app.request}
                onFocus={app.onFocus}
                createSkill={app.createSkill}
                save={app.save}
                record={app.record}
              />
            }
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
        />
      </div>
    </ModelContext.Provider>
  )
}

export type { SpaceAppViewProps }