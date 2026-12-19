import { SpaceAppSettingsPage } from './SpaceAppChrome'
import type { SpaceAppViewProps } from './SpaceAppView.types'

export function spaceAppViewSettingsProps(
  app: SpaceAppViewProps['app'],
  rename: SpaceAppViewProps['rename'],
  theme: SpaceAppViewProps['theme'],
  changeTheme: SpaceAppViewProps['changeTheme'],
  current: SpaceAppViewProps['current'],
  setAccounts: SpaceAppViewProps['setAccounts'],
): Parameters<typeof SpaceAppSettingsPage>[0] {
  return {
    agents: app.agents,
    makeMain: app.makeMain,
    memberships: app.memberships,
    deleteAgent: app.deleteAgent,
    update: app.update,
    space: app.space,
    rename,
    theme,
    changeTheme,
    section: app.section,
    choose: app.choose,
    selected: app.selected,
    select: app.select,
    current,
    files: app.files,
    setFiles: app.setFiles,
    save: app.save,
    createFile: app.createFile,
    open: app.open,
    services: app.services,
    setServices: app.setServices,
    setAccounts,
    setDefaultModel: app.setDefaultModel,
    toggle: app.toggle,
  }
}