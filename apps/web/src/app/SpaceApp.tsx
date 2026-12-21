import { useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react'
import { ListIcon, PlusIcon, SidebarSimpleIcon, XIcon } from '@phosphor-icons/react'
import { AgentsPage } from '../domains/agents/AgentsPage'
import { BackendContext } from '../domains/backend/BackendProvider'
import { ModelContext, type Account } from '../domains/credentials/Models'
import { resolveDefaultModel } from '../domains/credentials/modelCatalog'
import { Overview } from '../domains/overview/Overview'
import { ProjectsPage } from '../domains/projects/ProjectsPage'
import { Settings, type Section, type Theme } from '../domains/settings/Settings'
import { listSkills, type Skill } from '../domains/skills/skill'
import { SkillsPage } from '../domains/skills/SkillsPage'
import { useSkillActions } from '../domains/skills/useSkillActions'
import { WikiPage } from '../domains/wiki/WikiPage'
import { Roster } from '../domains/workspace/Roster'
import { RailButton } from '../domains/workspace/sidebarShared'
import type { WorkspaceRequest } from '../domains/workspace/Workspace'
import type { Agent, Item, LayoutMode, Space } from '../shared/model'
import { AppDock, pageLabel, type Page } from './AppDock'
import { AgentsArt } from './emptyArt'
import { PageEmpty, type PageFrame } from './SidePage'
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
  layout,
  changeLayout,
}: {
  accounts: Account[]
  spaces: Space[]
  current: string
  switchSpace: (id: string) => void
  rename: (name: string) => void
  theme: Theme
  changeTheme: (theme: Theme) => void
  layout: LayoutMode
  changeLayout: (layout: LayoutMode) => void
}) {
  const friendly = layout === 'friendly'
  const backend = useContext(BackendContext)
  const space = useSpace(current)
  const { agents, docs } = space
  const { addAgent, removeAgent, update, makeMain, memberships } = useAgentActions({
    spaceId: current,
    agents,
    spaces,
    memberships: backend.detail?.id === current ? backend.detail.memberships : undefined,
    refresh: space.refresh,
  })
  const name = spaces.find((s) => s.id === current)!.name

  const [page, setPage] = useState<Page>('Workspace')
  const [section, setSection] = useState<Section>('Space')
  // The agent to edit. An empty or removed ID selects the main agent.
  const [agentId, setAgentId] = useState('')
  const [modal, setModal] = useState<Modal>(null)
  const [focus, setFocus] = useState<Item | null>(null)
  const [request, setRequest] = useState<WorkspaceRequest | null>(null)

  useEffect(() => {
    document.title = `${pageLabel(layout, page)} · ${name} · Polvo`
  }, [layout, page, name])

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
  const editAgent = (id: string) => {
    setAgentId(id)
    if (friendly) go('Agents')
    else openSettings('Agents')
  }
  const [failure, setFailure] = useState('')
  /** Runs a change that no form waits for, and says so when it fails. */
  const run = (change: Promise<unknown>) => {
    setFailure('')
    change.catch((err) => setFailure(err instanceof Error ? err.message : 'Could not save the change.'))
  }
  const agentActions = {
    memberships,
    update: (agent: Agent, access?: string[]) => run(update(agent, access)),
    makeMain: (id: string) => run(makeMain(id)),
    deleteAgent: (id: string) => run(removeAgent(id).then(() => setAgentId(''))),
  }
  const fresh = (id: string) => open({ kind: 'chat', id }, false, true)
  // On a phone, Agents starts at the list, not at the agent that was edited last.
  const goFromDock = (next: Page) => {
    if (compact && next === 'Agents') setAgentId('')
    go(next)
  }
  const createAgent = () => setModal('New agent')

  const skills = useMemo(() => listSkills(docs), [docs])
  const skillActions = useSkillActions({ ...space, update, open })
  const saveSkill = (skill: Skill, assigned?: string[]) => run(skillActions.saveSkill(skill, assigned))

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
  const frame: PageFrame = {
    compact,
    head: (trail) => <SpaceBar {...bar} lead={compact && showLeft} trail={trail} />,
  }

  return (
    <ModelContext.Provider
      value={{
        accounts,
        defaultModel: resolveDefaultModel(space.defaultModel, accounts),
        // A key in the environment also counts, and health reports it.
        noModel: !accounts.length && backend.health?.prerequisites.provider_key.status !== 'ok',
        connect: () => openSettings('Credentials'),
      }}
    >
      <div className="app" style={rails.style}>
        {drawer && (
          <Button className="drawer-backdrop" aria-label="Close sidebar" onClick={() => setDrawer(null)} />
        )}
        {(!compact || left) && (
          <div ref={nav} className="nav">
            <AppDock layout={layout} page={page} go={goFromDock} search={() => setModal('Find anything')} />
            {left && agents.length > 0 && (compact || page === 'Workspace') && (
              <>
                <Roster
                  head={
                    <SpaceBar
                      {...bar}
                      trail={
                        <RailButton
                          title="Hide agents"
                          label={!compact && 'Agents'}
                          click={() => setLeft(false)}
                        >
                          <SidebarSimpleIcon />
                        </RailButton>
                      }
                    />
                  }
                  agents={agents}
                  chats={space.chats}
                  open={open}
                  focus={focus}
                  add={createAgent}
                  fresh={fresh}
                  edit={editAgent}
                />
                {!compact && rails.grip('left')}
              </>
            )}
          </div>
        )}
        <div className="app-body" inert={drawer === 'left'}>
          {(page === 'Overview' || page === 'Settings' || !agents.length) && frame.head()}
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
                files={!friendly}
              />
              {page === 'Overview' && (
                <Overview
                  agents={agents}
                  usage={space.usage}
                  open={open}
                  space={name}
                  fee={accounts.filter((a) => a.billingSpace === current).reduce((sum, a) => sum + a.fee, 0)}
                />
              )}
              {page === 'Agents' && (
                <AgentsPage
                  {...agentActions}
                  frame={frame}
                  agents={agents}
                  chats={space.chats}
                  selected={agentId}
                  select={setAgentId}
                  create={createAgent}
                  current={current}
                  files={docs}
                  skills={skills}
                  addSkill={saveSkill}
                  open={open}
                  fresh={fresh}
                  choose={openSettings}
                />
              )}
              {page === 'Skills' && (
                <SkillsPage
                  frame={frame}
                  agents={agents}
                  skills={skills}
                  files={docs}
                  filesError={space.filesError}
                  saveSkill={saveSkill}
                  deleteSkill={skillActions.deleteSkill}
                  open={open}
                />
              )}
              {page === 'Projects' && (
                <ProjectsPage frame={frame} spaceId={current} docs={docs} focus={focus} open={open} />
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
              {page === 'Settings' && (
                <Settings
                  {...agentActions}
                  agents={agents}
                  space={name}
                  rename={rename}
                  theme={theme}
                  changeTheme={changeTheme}
                  layout={layout}
                  changeLayout={changeLayout}
                  section={section}
                  choose={setSection}
                  create={createAgent}
                  selected={agentId}
                  select={setAgentId}
                  current={current}
                  files={docs}
                  skills={skills}
                  saveSkill={saveSkill}
                  open={open}
                  setDefaultModel={space.setDefaultModel}
                />
              )}
            </>
          ) : friendly && !space.error ? (
            <PageEmpty
              icon={<AgentsArt />}
              title="Your team starts here"
              actions={
                <Button variant="primary" onClick={createAgent}>
                  <PlusIcon />
                  Create your first agent
                </Button>
              }
            >
              <p>
                Agents are the helpers that do the work. Give each one a role, and ask them for what you need.
              </p>
            </PageEmpty>
          ) : (
            <main className="overview">
              <p>{space.error ?? 'No agents in this space.'}</p>
            </main>
          )}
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
          createFile={space.createFile}
          createAgent={async (agentName) => editAgent(await addAgent(agentName))}
          friendly={friendly}
        />
      </div>
    </ModelContext.Provider>
  )
}
