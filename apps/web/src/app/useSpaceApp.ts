import type { Account } from '../domains/credentials/Models'
import { type Theme } from '../domains/settings/Settings'
import type { Item } from '../shared/model'
import { type Space } from '../shared/agentSpaces'
import { useSpaceAppModels } from './useSpaceAppModels'
import { useSpaceAppNavigation } from './useSpaceAppNavigation'
import { useSpaceAppShell } from './useSpaceAppShell'

export type SpacePage = 'Workspace' | 'Settings' | 'Overview'
export type SpaceRequest = { item: Item; seq: number; mode: 'open' | 'keep' | 'split' | 'new' }

export function useSpaceApp({
  accounts,
  spaces,
  current,
  demo,
  switchSpace,
  createSpace,
  initialPage,
  initialSection,
}: {
  accounts: Account[]
  spaces: Space[]
  current: string
  demo: boolean
  switchSpace: (id: string) => void
  createSpace: (name: string) => void
  theme: Theme
  initialPage?: SpacePage
  initialSection?: import('../domains/settings/Settings').Section
}) {
  const models = useSpaceAppModels(accounts, spaces, current, demo)
  const shell = useSpaceAppShell(models.mainId, initialPage, initialSection)
  function deleteAgent(id: string) {
    void models.removeAgent(id)
    shell.select(models.mainId)
  }
  const nav = useSpaceAppNavigation({
    space: models.space,
    page: shell.page,
    setPage: shell.setPage,
    spaceMenu: shell.spaceMenu,
    send: shell.send,
    setDrawer: shell.setDrawer,
    modal: shell.modal,
    toggle: shell.toggle,
    dialog: shell.dialog,
    type: shell.type,
    value: shell.value,
    rootPath: shell.rootPath,
    setRootPath: shell.setRootPath,
    live: models.live,
    createFile: models.createFile,
    spaces,
    demo,
    createSpace,
    agents: models.agents,
    defaultModel: models.defaultModel,
    addAgent: models.addAgent,
    select: shell.select,
    choose: shell.choose,
    files: models.files,
    setFiles: models.setFiles,
    focus: shell.focus,
    docs: models.docs,
  })

  return {
    ...models,
    ...shell,
    ...nav,
    deleteAgent,
    request: shell.request,
    current,
    demo,
    switchSpace,
  }
}