import { useCallback, useContext, useEffect, useRef, useState } from 'react'
import { ListIcon, MagnifyingGlassIcon, SidebarSimpleIcon } from '@phosphor-icons/react'
import { BackendContext } from '../domains/backend/BackendProvider'
import { ModelContext, type Account } from '../domains/credentials/Models'
import { resolveDefaultModel } from '../domains/credentials/modelCatalog'
import { Overview } from '../domains/overview/Overview'
import { Settings, type Section, type Theme } from '../domains/settings/Settings'
import { Roster } from '../domains/workspace/Roster'
import { RailButton } from '../domains/workspace/sidebarShared'
import type { WorkspaceRequest } from '../domains/workspace/Workspace'
import type { Item, Space } from '../shared/model'
import { AppDock, type Page } from './AppDock'
import { SpaceBar } from './SpaceBar'
import { SpaceDialog, type Modal } from './SpaceDialog'
import { useAgentActions } from './useAgentActions'
import { useRails } from './useRails'
import { useSpace } from './useSpace'
import { WorkspacePage } from './WorkspacePage'
import { Button } from '../ui/Button'

export function SpaceApp({
  accounts,
  spaces,
  current,
  switchSpace,
  rename,
  theme,
  changeTheme,
}: {
  accounts: Account[]
  spaces: Space[]
  current: string
  switchSpace: (id: string) => void
  rename: (name: string) => void
  theme: Theme
  changeTheme: (theme: Theme) => void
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

  const [page, setPage] = useState<Page>('Workspace')
  const [section, setSection] = useState<Section>('Space')
  // An empty or removed ID selects the main agent.
  const [settingsAgent, setSettingsAgent] = useState('')
  const [modal, setModal] = useState<Modal>(null)
  const [focus, setFocus] = useState<Item | null>(null)
  const [request, setRequest] = useState<WorkspaceRequest | null>(null)

  useEffect(() => {
    document.title = `${page} · ${name} · Polvo`
  }, [page, name])

  useEffect(() => {
    function keys(e: KeyboardEvent) {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setModal('Find anything')
      }
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [])

  const rails = useRails()
  const { compact, left, setLeft, drawer, setDrawer } = rails
  const nav = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (drawer !== 'left') return
    const opener = document.activeElement as HTMLElement | null
    nav.current?.querySelector<HTMLButtonElement>('[aria-current="page"]')?.focus()
    return () => opener?.focus()
  }, [drawer])

  const go = useCallback(
    (next: Page) => {
      setPage(next)
      setModal(null)
      setDrawer(null)
    },
    [setDrawer],
  )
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

  const bar = { space: name, spaces, current, switchSpace, openDialog: setModal }
  const showLeft = (
    <RailButton
      title={compact ? 'Open menu' : 'Show agents'}
      label={!compact && 'Agents'}
      click={() => setLeft(true)}
    >
      {compact ? <ListIcon /> : <SidebarSimpleIcon />}
    </RailButton>
  )

  return (
    <ModelContext.Provider
      value={{
        accounts,
        defaultModel: resolveDefaultModel(space.defaultModel, accounts),
        // A key in the environment also counts, and health reports it.
        noModel: !accounts.length && backend.health?.prerequisites.provider_key.status !== 'ok',
        connect: () => {
          setSection('Credentials')
          go('Settings')
        },
      }}
    >
      <div className="app" style={rails.style}>
        {drawer && (
          <Button className="drawer-backdrop" aria-label="Close sidebar" onClick={() => setDrawer(null)} />
        )}
        {(!compact || left) && (
          <div ref={nav} className="nav">
            <AppDock page={page} go={go} />
            {left && agents.length > 0 && (compact || page === 'Workspace') && (
              <>
                <Roster
                  head={
                    <SpaceBar
                      {...bar}
                      trail={
                        <RailButton title="Hide agents" label={!compact && 'Agents'} click={() => setLeft(false)}>
                          <SidebarSimpleIcon />
                        </RailButton>
                      }
                    />
                  }
                  agents={agents}
                  chats={space.chats}
                  open={open}
                  focus={focus}
                  add={() => setModal('New agent')}
                  fresh={(id) => open({ kind: 'chat', id }, false, false, true)}
                  edit={editAgent}
                />
                {!compact && rails.grip('left')}
              </>
            )}
          </div>
        )}
        <div className="app-body" inert={drawer === 'left'}>
          {(page !== 'Workspace' || !agents.length) && (
            <SpaceBar
              {...bar}
              lead={compact && showLeft}
              trail={
                <RailButton title="Find anything" click={() => setModal('Find anything')}>
                  <MagnifyingGlassIcon />
                </RailButton>
              }
            />
          )}
          {agents.length ? (
            <>
              <WorkspacePage
                hidden={page !== 'Workspace'}
                rails={rails}
                leftEdge={(compact || !left) && showLeft}
                agents={agents}
                chats={space.chats}
                docs={docs}
                filesError={space.filesError}
                focus={focus}
                onFocus={setFocus}
                request={request}
                open={open}
                openDialog={setModal}
                save={space.save}
                loadFile={space.loadFile}
                createFile={space.createFile}
              />
              {page === 'Overview' && (
                <Overview
                  agents={agents}
                  usage={space.usage}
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
                  files={docs}
                  save={space.save}
                  createFile={space.createFile}
                  open={open}
                  setDefaultModel={space.setDefaultModel}
                />
              )}
            </>
          ) : (
            <main className="overview">
              <p>{space.error ?? 'No agents in this space.'}</p>
            </main>
          )}
        </div>
        <SpaceDialog
          modal={modal}
          spaceId={current}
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
