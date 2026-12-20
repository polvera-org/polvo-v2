import { useCallback, useContext, useEffect, useState } from 'react'
import { BackendContext } from '../domains/backend/BackendProvider'
import { ModelContext, type Account } from '../domains/credentials/Models'
import { resolveDefaultModel } from '../domains/credentials/modelCatalog'
import { Overview } from '../domains/overview/Overview'
import { Settings, type Section, type Theme } from '../domains/settings/Settings'
import type { WorkspaceRequest } from '../domains/workspace/Workspace'
import type { Item, Space } from '../shared/model'
import { AppDock, type Page } from './AppDock'
import { AppHeader } from './AppHeader'
import { SpaceDialog, type Modal } from './SpaceDialog'
import { useAgentActions } from './useAgentActions'
import { useSpace } from './useSpace'
import { WorkspacePage } from './WorkspacePage'

export function SpaceApp({
  accounts,
  spaces,
  current,
  switchSpace,
  rename,
  theme,
  changeTheme,
  initialPage = 'Workspace',
  initialSection = 'Space',
}: {
  accounts: Account[]
  spaces: Space[]
  current: string
  switchSpace: (id: string) => void
  rename: (name: string) => void
  theme: Theme
  changeTheme: (theme: Theme) => void
  initialPage?: Page
  initialSection?: Section
}) {
  const backend = useContext(BackendContext)
  const space = useSpace(current)
  const { agents, docs } = space
  const { addAgent, removeAgent, ...agentActions } = useAgentActions({
    spaceId: current,
    agents,
    spaces,
    memberships: backend.detail?.id === current ? backend.detail.memberships : undefined,
    refresh: space.refresh,
  })
  const name = spaces.find((s) => s.id === current)!.name

  const [page, setPage] = useState(initialPage)
  const [section, setSection] = useState(initialSection)
  // An empty or removed ID selects the main agent.
  const [settingsAgent, setSettingsAgent] = useState('')
  const [modal, setModal] = useState<Modal>(null)
  const [focus, setFocus] = useState<Item | null>(null)
  const [request, setRequest] = useState<WorkspaceRequest | null>(null)

  useEffect(() => {
    document.documentElement.dataset.theme = theme
  }, [theme])
  useEffect(() => {
    document.title = `${page} · ${name} · Polvo`
  }, [page, name])

  const go = useCallback((next: Page) => {
    setPage(next)
    setModal(null)
  }, [])
  const open = useCallback(
    (item: Item, split = false, keep = false, fresh = false) => {
      go('Workspace')
      setRequest((prev) => ({
        item,
        seq: (prev?.seq ?? 0) + 1,
        mode: fresh ? 'new' : split ? 'split' : keep ? 'keep' : 'open',
      }))
    },
    [go],
  )
  const editAgent = (id: string) => {
    setSettingsAgent(id)
    setSection('Agents')
    go('Settings')
  }

  return (
    <ModelContext.Provider
      value={{ accounts, defaultModel: resolveDefaultModel(space.defaultModel, accounts) }}
    >
      <div className="app">
        <AppDock page={page} go={go} />
        <div className="app-body">
          <AppHeader
            space={name}
            spaces={spaces}
            current={current}
            page={page}
            switchSpace={switchSpace}
            openDialog={setModal}
          />
          {agents.length ? (
            <>
              <WorkspacePage
                hidden={page !== 'Workspace'}
                agents={agents}
                chats={space.chats}
                docs={docs}
                focus={focus}
                onFocus={setFocus}
                request={request}
                open={open}
                openDialog={setModal}
                editAgent={editAgent}
                save={space.save}
                loadFile={space.loadFile}
                reloadFile={space.reloadFile}
                createFile={space.createFile}
              />
              {page === 'Overview' && (
                <Overview
                  agents={agents}
                  open={open}
                  space={name}
                  fee={accounts
                    .filter((a) => a.billingSpace === current)
                    .reduce((sum, a) => sum + a.fee, 0)}
                />
              )}
              {page === 'Settings' && (
                <Settings
                  {...agentActions}
                  agents={agents}
                  deleteAgent={(id) => {
                    void removeAgent(id)
                    setSettingsAgent('')
                  }}
                  space={name}
                  rename={rename}
                  theme={theme}
                  changeTheme={changeTheme}
                  section={section}
                  choose={setSection}
                  create={() => setModal('New agent')}
                  selected={settingsAgent}
                  select={setSettingsAgent}
                  current={current}
                  files={space.files}
                  setFiles={space.setFiles}
                  save={space.save}
                  createFile={space.createFile}
                  open={open}
                  setDefaultModel={space.setDefaultModel}
                />
              )}
            </>
          ) : (
            <main className="overview">
              <p>{space.error ?? (space.loading ? 'Loading space…' : 'No agents in this space.')}</p>
            </main>
          )}
        </div>
        <SpaceDialog
          modal={modal}
          close={() => setModal(null)}
          agents={agents}
          docs={docs}
          focus={focus}
          open={open}
          createFile={space.createFile}
          createAgent={async (agentName) => editAgent(await addAgent(agentName))}
        />
      </div>
    </ModelContext.Provider>
  )
}
