import { useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react'
import { PlusIcon, UsersIcon, XIcon } from '@phosphor-icons/react'
import { Automations } from '../domains/automations/Automations'
import { BackendContext } from '../domains/backend/BackendProvider'
import { FilesContext } from '../domains/chat/filesContext'
import { chatsFromThreads } from '../domains/chat/chatsFromThreads'
import { ModelContext, type Account } from '../domains/credentials/Models'
import { resolveDefaultModel } from '../domains/credentials/modelCatalog'
import { Overview } from '../domains/overview/Overview'
import { Settings, type Section, type Theme } from '../domains/settings/Settings'
import type { Tick } from '../domains/settings/unsavedEdits'
import { listSkills, type Skill } from '../domains/skills/skill'
import { useSkillActions } from '../domains/skills/useSkillActions'
import { TasksPage } from '../domains/tasks/TasksPage'
import { WikiPage } from '../domains/wiki/WikiPage'
import { Roster } from '../domains/workspace/Roster'
import { RailButton } from '../domains/workspace/sidebarShared'
import type { WorkspaceRequest } from '../domains/workspace/Workspace'
import { useStored, type Agent, type Item, type Space } from '../shared/model'
import { AppDock, PhoneNav, type Page } from './AppDock'
import type { PageFrame } from './SidePage'
import { SpaceBar } from './SpaceBar'
import { SpaceDialog, type Modal } from './SpaceDialog'
import { useAgentActions } from './useAgentActions'
import { useKeyboardInset } from './useKeyboardInset'
import { useRails } from './useRails'
import { useSelectedAgent } from './useSelectedAgent'
import { useSpace } from './useSpace'
import { useSwipe } from './useSwipe'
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
  /** Null when they did not load. */
  accounts: Account[] | null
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
  const loaded = backend.detail?.id === current
  const { addAgent, removeAgent, update, makeMain, memberships } = useAgentActions({
    spaceId: current,
    agents,
    spaces,
    loaded,
    memberships: loaded ? backend.detail?.memberships : undefined,
    refresh: space.refresh,
  })
  const name = spaces.find((s) => s.id === current)!.name

  const [page, setPage] = useState<Page>('Workspace')
  const [section, setSection] = useState<Section>('Space')
  const { agentId, setAgentId, renamed, editorKey } = useSelectedAgent(current, backend.detail)
  // The provider whose editor Settings should open.
  const [provider, setProvider] = useState<string>()
  const [modal, setModal] = useState<Modal>(null)
  const [focus, setFocus] = useState<Item | null>(null)
  const [task, setTask] = useStored<string | null>('task-open', null)
  // The turn that Logs shows, after the ones that led to it.
  const [trail, setTrail] = useState<string[]>([])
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

  useKeyboardInset()
  const rails = useRails()
  const { compact, left, setLeft, drawer, setDrawer } = rails
  const app = useRef<HTMLDivElement>(null)
  useSwipe(app, compact && agents.length > 0, page === 'Workspace', drawer, setDrawer)
  const nav = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (drawer !== 'left') return
    const opener = document.activeElement as HTMLElement | null
    const find = (button: string) => nav.current?.querySelector<HTMLButtonElement>(button)
    // The open chat, or the way out when the list does not show it.
    ;(find('[aria-current="page"]') ?? find('[aria-label="Hide agents"]'))?.focus({
      preventScroll: true,
      // Nobody has used a key or a button yet: a swipe opened it, which needs no ring.
      focusVisible: opener === document.body ? false : undefined,
    } as FocusOptions)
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
    (item: Item, split = false, fresh = false) => {
      go('Workspace')
      setRequest((prev) => ({
        item,
        seq: (prev?.seq ?? 0) + 1,
        mode: fresh ? 'new' : split ? 'split' : 'open',
      }))
    },
    [go],
  )
  const openSettings = (next: Section) => {
    setSection(next)
    go('Settings')
  }
  const openTask = (id: string) => {
    setTask(id)
    go('Tasks')
  }
  const openLog = (runId: string) => {
    setTrail([runId])
    openSettings('Logs')
  }
  const editAgent = (id: string) => {
    setAgentId(id)
    openSettings('Agents')
  }
  const [failure, setFailure] = useState('')
  /** Shows a failure; resolves to whether the change was saved. */
  const run = (change: Promise<unknown>) => {
    setFailure('')
    return change.then(
      () => true,
      (err) => {
        setFailure(err instanceof Error ? err.message : 'Could not save the change.')
        return false
      },
    )
  }
  const agentActions = {
    memberships,
    loaded,
    update: (agent: Agent, ticks: Tick[]) => run(update(agent, ticks)),
    makeMain: (id: string) => run(makeMain(id)),
    deleteAgent: (id: string) => removeAgent(id).then(() => setAgentId('')),
    fail: setFailure,
    openChat: (thread: string) => {
      // As the page lists it: the main chat of an agent goes by `main`, not by its id.
      const threads = backend.space?.threads.filter((t) => t.id === thread) ?? []
      const [chat] = chatsFromThreads(current, threads, [])
      if (chat) open({ kind: 'chat', id: chat.agent, thread: chat.thread })
    },
  }
  const fresh = (id: string) => open({ kind: 'chat', id }, false, true)
  const createAgent = () => setModal('New agent')

  const skills = useMemo(() => listSkills(docs), [docs])
  const skillActions = useSkillActions({ ...space, spaceId: current, update, open })
  const saveSkill = (skill: Skill, assigned?: string[]) => run(skillActions.saveSkill(skill, assigned))

  const dock = { page, go, search: () => setModal('Find anything') }
  const bar = { space: name, spaces, current, switchSpace, openDialog: setModal }
  const showLeft = (
    <RailButton
      title="Show agents"
      label={!compact && 'Agents'}
      click={() => setLeft(true)}
    >
      <UsersIcon />
    </RailButton>
  )
  const frame: PageFrame = {
    compact,
    head: (trail) => <SpaceBar {...bar} lead={compact && agents.length > 0 && showLeft} trail={trail} />,
  }

  return (
    <ModelContext.Provider
      value={{
        accounts: accounts ?? [],
        defaultModel: resolveDefaultModel(space.defaultModel, accounts ?? []),
        // A key in the environment also counts, and health reports it.
        noModel: accounts?.length === 0 && backend.health?.prerequisites.provider_key.status !== 'ok',
        connect: () => openSettings('Credentials'),
      }}
    >
      <FilesContext value={docs}>
        <div ref={app} className="app">
          <Button
            className="drawer-backdrop"
            inert={!drawer}
            aria-label="Close sidebar"
            onClick={() => setDrawer(null)}
          />
          <div ref={nav} className="nav" inert={compact && !left}>
            {!compact && <AppDock {...dock} />}
            {agents.length > 0 && (compact || page === 'Workspace') && (
              <Roster
                inert={!compact && !left}
                head={
                  <SpaceBar
                    {...bar}
                    trail={
                      <RailButton title="Hide agents" click={() => setLeft(false)}>
                        <XIcon />
                      </RailButton>
                    }
                  />
                }
                agents={agents}
                chats={space.chats}
                open={open}
                focus={focus}
                manage={() => openSettings('Agents')}
                fresh={fresh}
                edit={editAgent}
              />
            )}
          </div>
          <div className="app-body" inert={drawer === 'left'}>
            {(page === 'Overview' || page === 'Automations' || page === 'Settings' || !agents.length) && frame.head()}
            {agents.length ? (
              <>
                <WorkspacePage
                  hidden={page !== 'Workspace'}
                  rails={rails}
                  leftEdge={
                    <div className="pw-edge" inert={!compact && left}>
                      {showLeft}
                    </div>
                  }
                  agents={agents}
                  renamed={renamed}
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
                  openLog={openLog}
                />
                {page === 'Overview' && (
                  <Overview
                    spaceId={current}
                    space={name}
                    agents={agents}
                    accounts={accounts}
                    usage={space.usage}
                    usageFailed={space.usageFailed}
                    openChat={(id, thread) => open({ kind: 'chat', id, thread })}
                    openTask={openTask}
                    openTasks={() => {
                      setTask(null)
                      go('Tasks')
                    }}
                    openAccount={(provider) => {
                      setProvider(provider)
                      openSettings('Credentials')
                    }}
                  />
                )}
                {page === 'Tasks' && (
                  <TasksPage
                    frame={frame}
                    spaceId={current}
                    agents={agents}
                    docs={docs}
                    current={task}
                    setCurrent={setTask}
                    open={open}
                    startChat={(id, draft, title) => open({ kind: 'chat', id, draft, title }, false, true)}
                    save={space.save}
                    loadFile={space.loadFile}
                    createFile={space.createFile}
                  />
                )}
                {page === 'Wiki' && (
                  <WikiPage
                    frame={frame}
                    spaceId={current}
                    agents={agents}
                    docs={docs}
                    filesError={space.filesError}
                    open={open}
                    save={space.save}
                    loadFile={space.loadFile}
                    createFile={space.createFile}
                  />
                )}
                {page === 'Automations' && (
                  <Automations key={current} spaceId={current} agents={agents} files={docs} />
                )}
                {page === 'Settings' && (
                  <Settings
                    {...agentActions}
                    agents={agents}
                    space={name}
                    rename={rename}
                    theme={theme}
                    changeTheme={changeTheme}
                    section={section}
                    choose={setSection}
                    create={createAgent}
                    selected={agentId}
                    select={setAgentId}
                    editorKey={editorKey}
                    current={current}
                    files={docs}
                    skills={skills}
                    saveSkill={saveSkill}
                    deleteSkill={skillActions.deleteSkill}
                    open={open}
                    setDefaultModel={space.setDefaultModel}
                    provider={provider}
                    providerOpened={() => setProvider(undefined)}
                    narrow={rails.narrow}
                    trail={trail}
                    setTrail={setTrail}
                  />
                )}
              </>
            ) : (
              <main className="overview">
                <p>{space.error ?? 'No agents in this space.'}</p>
              </main>
            )}
            {compact && <PhoneNav {...dock} />}
          </div>
          {failure && (
            <div className="pv-error app-failure" role="alert">
              <span>{failure}</span>
              <Button aria-label="Dismiss" onClick={() => setFailure('')}>
                <XIcon />
              </Button>
            </div>
          )}
          <SpaceDialog
            modal={modal}
            spaceId={current}
            close={() => setModal(null)}
            agents={agents}
            docs={docs}
            focus={focus}
            open={open}
            openTask={openTask}
            createFile={space.createFile}
            createAgent={async (agentName) => editAgent(await addAgent(agentName))}
          />
        </div>
      </FilesContext>
    </ModelContext.Provider>
  )
}
