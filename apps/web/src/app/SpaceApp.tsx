import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent,
  type ReactNode,
} from 'react'
import {
  CaretDownIcon,
  CheckIcon,
  PlusIcon,
  CubeIcon,
  GearSixIcon,
  MagnifyingGlassIcon,
  SidebarSimpleIcon,
  HouseIcon,
  FileTextIcon,
  XIcon,
  QuestionIcon,
} from '@phosphor-icons/react'
import { Avatar } from '../shared/Avatar'
import { team, fileSeed, useStored, colors, SpacePrefix, type Agent, type Item } from '../shared/model'
import { Settings, type Section, type Theme } from '../domains/settings/Settings'
import { ModelContext, baseModel, resolveAgent, type Account } from '../domains/credentials/Models'
import { demoServices, type Service } from '../domains/credentials/Credentials'
import { listSkills, skillSlug, skillText } from '../domains/skills/Skills'
import { Files, Roster, RailButton } from '../domains/workspace/Sidebars'
import { Overview } from '../domains/overview/Overview'
import { Workspace } from '../domains/workspace/Workspace'
import { useAgentSpaces, type Space } from '../shared/agentSpaces'
import { Content } from '../domains/chat/Content'
import { launchPlan, previousPlanPath } from '../domains/plans/flow'
import { useChats } from '../shared/chats'
import { SpaceDialogs, type Modal } from './SpaceDialogs'
import { TeamFolderIcon } from './TeamFolderIcon'

type Page = 'Workspace' | 'Settings' | 'Overview'
type Request = { item: Item; seq: number; mode: 'open' | 'keep' | 'split' | 'new' }

export function SpaceApp({
  accounts,
  setAccounts,
  spaces,
  current,
  demo,
  switchSpace,
  createSpace,
  rename,
  theme,
  changeTheme,
}: {
  accounts: Account[]
  setAccounts: (a: Account[]) => void
  spaces: Space[]
  current: string
  demo: boolean
  switchSpace: (id: string) => void
  createSpace: (name: string) => void
  rename: (name: string) => void
  theme: Theme
  changeTheme: (theme: Theme) => void
}) {
  const space = spaces.find((s) => s.id === current)!.name
  const spaceMenu = useRef<HTMLDivElement>(null)
  const { roster, mainId, memberships, update, makeMain, addAgent, removeAgent } = useAgentSpaces(
    spaces,
    current,
  )
  const [defaultModel, setDefaultModel] = useStored('default-model', baseModel)
  const [services, setServices] = useStored<Service[]>('services', demo ? demoServices : [])
  const agents = useMemo(
    () =>
      roster.map((a) =>
        resolveAgent(
          {
            ...a,
            status:
              a.status ?? (demo ? team.find((seed) => seed.id === a.id)?.status : undefined) ?? 'idle',
            skills:
              a.skills ??
              (demo && a.id === 'nova'
                ? ['skills/Research/SKILL.md', 'skills/Copywriting/SKILL.md']
                : demo && a.id === 'polvo'
                  ? ['skills/Research/SKILL.md']
                  : []),
            credentials:
              a.credentials ??
              (demo && a.id === 'ada' && services.some((s) => s.id === 'linear') ? ['linear'] : []),
          },
          defaultModel,
        ),
      ),
    [roster, demo, defaultModel, services],
  )
  const [storedFiles, setFiles] = useStored(
    'files',
    demo
      ? fileSeed
      : [{ path: 'wiki/Index.md', text: `# ${space}\n\nShared knowledge for this space.` }],
  )
  const files = useMemo(() => {
    if (!demo || storedFiles.some((d) => d.path === launchPlan.path)) return storedFiles
    if (storedFiles.some((d) => d.path === previousPlanPath))
      return storedFiles.map((d) => (d.path === previousPlanPath ? { ...d, path: launchPlan.path } : d))
    return [...storedFiles, launchPlan]
  }, [demo, storedFiles])
  useEffect(() => {
    if (demo && files !== storedFiles) setFiles(files)
  }, [demo, files, storedFiles, setFiles])
  const fee = accounts.filter((a) => a.billingSpace === current).reduce((sum, a) => sum + a.fee, 0)
  const [page, setPage] = useState<Page>('Workspace')
  const [section, choose] = useState<Section>('Space')
  const [selected, select] = useState(mainId)
  function deleteAgent(id: string) {
    removeAgent(id)
    select(mainId)
  }
  const { chats, record } = useChats(agents)
  const [focus, onFocus] = useState<Item | null>(null)
  const [request, send] = useState<Request | null>(null)
  const [modal, toggle] = useState<Modal>(null)
  const [value, type] = useState('')
  const [deskLeft, showLeft] = useStored('left', true)
  const [deskRight, showRight] = useStored('right', true)
  const [width, setWidth] = useState(innerWidth)
  const [drawer, setDrawer] = useState<'left' | 'right' | null>(null)
  useEffect(() => {
    const resize = () => {
      setWidth(innerWidth)
      setDrawer(null)
    }
    window.addEventListener('resize', resize)
    return () => window.removeEventListener('resize', resize)
  }, [])
  const left = width <= 760 ? drawer === 'left' : deskLeft
  const right = width <= 1020 ? drawer === 'right' : deskRight
  const setLeft = (show: boolean) => (width <= 760 ? setDrawer(show ? 'left' : null) : showLeft(show))
  const setRight = (show: boolean) =>
    width <= 1020 ? setDrawer(show ? 'right' : null) : showRight(show)
  const [widths, setWidths] = useStored('widths', { left: 226, right: 244 })
  const dialog = useRef<HTMLDialogElement>(null)
  const docs = useMemo(
    () => [...files, ...agents.map((a) => ({ path: `agents/${a.id}/SOUL.md`, text: a.soul }))],
    [agents, files],
  )
  function createSkill(agent: Agent, name: string, body: string) {
    const slug = skillSlug(name)
    if (!slug || !body) return 'Give the skill a name and instructions.'
    const path = `skills/${slug}/SKILL.md`
    if (listSkills(files).some((s) => skillSlug(s.name) === slug || s.id.toLowerCase() === path))
      return 'That skill already exists. I left the original and its assignments unchanged.'
    const text = skillText({
      id: path,
      name,
      body,
      description: body.split('\n')[0].slice(0, 140),
      meta: {},
    })
    setFiles([...files, { path, text }])
    update({ ...agent, skills: [...(agent.skills ?? []), path] })
    return `I created ${name} and assigned it only to myself. You can review it and share it in Settings → Skills.`
  }
  const save = (path: string, text: string) => {
    const agent = agents.find((a) => path === `agents/${a.id}/SOUL.md`)
    if (agent) update({ ...agent, soul: text })
    else setFiles(files.map((d) => (d.path === path ? { path, text } : d)))
  }
  useEffect(() => {
    document.documentElement.dataset.theme = theme
  }, [theme])
  useEffect(() => {
    document.title = `${page} · ${space} · Polvo`
  }, [page, space])
  useEffect(() => {
    if (modal) {
      type('')
      dialog.current?.showModal()
    } else dialog.current?.close()
  }, [modal])
  useEffect(() => {
    function keys(e: KeyboardEvent) {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        spaceMenu.current?.hidePopover()
        toggle('Find anything')
      }
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [])
  const go = useCallback((page: Page) => {
    setPage(page)
    toggle(null)
  }, [])
  const open = useCallback(
    (item: Item, split = false, keep = false, fresh = false) => {
      go('Workspace')
      send((prev) => ({
        item,
        seq: (prev?.seq ?? 0) + 1,
        mode: fresh ? 'new' : split ? 'split' : keep ? 'keep' : 'open',
      }))
      setDrawer(null)
    },
    [go],
  )
  function resize(e: PointerEvent<HTMLDivElement>, side: 'left' | 'right') {
    e.currentTarget.setPointerCapture(e.pointerId)
    const x = e.clientX,
      start = widths[side]
    e.currentTarget.onpointermove = (ev) =>
      setWidths((w) => ({
        ...w,
        [side]: Math.max(
          184,
          Math.min(innerWidth * 0.3, 360, start + (ev.clientX - x) * (side === 'left' ? 1 : -1)),
        ),
      }))
    e.currentTarget.onlostpointercapture = () => {
      ;(e.target as HTMLElement).onpointermove = null
    }
  }
  const clean = value.trim()
  const projectRoot =
    (focus?.kind === 'file' && focus.id.match(/^projects\/[^/]+\//)?.[0]) ||
    (demo
      ? 'projects/Atlas/'
      : (files.find((f) => /^projects\/[^/]+\//.test(f.path))?.path.match(/^projects\/[^/]+\//)?.[0] ??
        'projects/'))
  const path = /^(projects|wiki|skills)\//.test(clean)
    ? clean
    : /\.plan$/i.test(clean)
      ? `${projectRoot}${clean.includes('/') ? '' : 'plans/'}${clean}`
      : `projects/${demo ? 'Atlas/' : ''}${clean}`
  const duplicateSpace = spaces.some((s) => s.name.toLowerCase() === clean.toLowerCase())
  const validPath =
    !path.split('/').some((p) => !p || p === '.' || p === '..') &&
    !docs.some((d) => d.path === path || d.path.startsWith(path + '/') || path.startsWith(d.path + '/'))
  const hits = [
    ...agents.map((a) => ({ id: a.id, kind: 'chat' as const, label: a.name, agent: a })),
    ...docs.map((d) => ({ id: d.path, kind: 'file' as const, label: d.path, agent: undefined })),
  ].filter((x) => x.label.toLowerCase().includes(clean.toLowerCase()))
  function submit() {
    if (modal === 'Find anything' && hits[0]) open({ kind: hits[0].kind, id: hits[0].id })
    if (!clean) return
    if (modal === 'Add space' && !duplicateSpace) createSpace(clean)
    else if (modal === 'New agent') {
      const id = crypto.randomUUID().slice(0, 8)
      addAgent({
        id,
        name: clean,
        role: 'Specialist',
        color: colors[agents.length % colors.length],
        status: 'idle',
        model: defaultModel.model,
        useDefault: true,
        soul: '',
      })
      select(id)
      choose('Agents')
      go('Settings')
    } else if (modal === 'New file' && validPath) {
      setFiles([...files, { path, text: '' }])
      open({ kind: 'file', id: path }, false, true)
    }
  }
  return (
    <ModelContext.Provider value={{ accounts, defaultModel }}>
      <div
        className="app"
        style={{ '--left': widths.left + 'px', '--right': widths.right + 'px' } as CSSProperties}
      >
        <nav className="dock" aria-label="Main">
          <div className="brand">
            <Avatar agent={team[0]} size={38} />
          </div>
          {(['Overview', 'Workspace', 'Settings'] as const).map((name, index) => {
            const Icon = [HouseIcon, TeamFolderIcon, GearSixIcon][index]
            return (
              <button
                key={name}
                onClick={() => go(name)}
                title={name}
                aria-label={name}
                aria-current={page === name ? 'page' : undefined}
              >
                <Icon size={23} weight={page === name ? 'fill' : 'regular'} />
              </button>
            )
          })}
        </nav>
        <div className="app-body">
          <header className="app-top">
            <button className="space-name" title="Switch space" popoverTarget="space-menu">
              <CubeIcon size={19} weight="duotone" />
              <strong>{space}</strong>
              <CaretDownIcon size={12} />
            </button>
            <div ref={spaceMenu} id="space-menu" popover="auto" className="space-menu">
              <strong>Spaces</strong>
              {spaces.map((s) => (
                <button
                  key={s.id}
                  aria-current={s.id === current}
                  onClick={() => {
                    spaceMenu.current?.hidePopover()
                    switchSpace(s.id)
                  }}
                >
                  <CubeIcon size={17} />
                  <span>{s.name}</span>
                  {s.id === current && <CheckIcon size={15} />}
                </button>
              ))}
              <button
                onClick={() => {
                  spaceMenu.current?.hidePopover()
                  toggle('Add space')
                }}
              >
                <PlusIcon size={17} />
                Add space
              </button>
            </div>
            <span className="slash">/</span>
            <span className="page-name">{page}</span>
            <span className="spacer" />
            <span className="demo-label">{demo ? 'Demo space' : 'Local preview'}</span>
            <button
              className="find"
              onClick={() => toggle('Find anything')}
              aria-label="Search workspace"
            >
              <MagnifyingGlassIcon size={16} /> <span>Search</span>
              <kbd>⌘ K</kbd>
            </button>
            <RailButton title="Workspace tips" click={() => toggle('Workspace tips')}>
              <QuestionIcon size={20} />
            </RailButton>
          </header>
          <div className="work-shell" hidden={page !== 'Workspace'}>
            {drawer && (
              <button
                className="drawer-backdrop"
                aria-label="Close sidebar"
                onClick={() => setDrawer(null)}
              />
            )}
            {left && (
              <>
                <Roster
                  agents={agents}
                  chats={chats}
                  open={open}
                  focus={focus}
                  add={() => toggle('New agent')}
                  close={() => setLeft(false)}
                  fresh={(id) => open({ kind: 'chat', id }, false, false, true)}
                  edit={(id) => {
                    select(id)
                    choose('Agents')
                    setDrawer(null)
                    go('Settings')
                  }}
                />
                <div
                  className="side-grip left"
                  onPointerDown={(e) => resize(e, 'left')}
                  onDoubleClick={() => setWidths({ ...widths, left: 226 })}
                />
              </>
            )}
            <div className="stage">
              <Workspace
                chats={chats}
                compact={width <= 760}
                search={() => toggle('Find anything')}
                browseFiles={() => {
                  setRight(true)
                  requestAnimationFrame(() =>
                    document.querySelector<HTMLButtonElement>('.explorer .tree-open')?.focus(),
                  )
                }}
                agents={agents}
                docs={docs}
                request={request}
                onFocus={onFocus}
                leftEdge={
                  !left && (
                    <RailButton title="Show agents" click={() => setLeft(true)}>
                      <SidebarSimpleIcon />
                      <span className="rail-label">Agents</span>
                    </RailButton>
                  )
                }
                rightEdge={
                  !right && (
                    <RailButton title="Show files" click={() => setRight(true)}>
                      <SidebarSimpleIcon mirrored />
                      <span className="rail-label">Files</span>
                    </RailButton>
                  )
                }
                renderItem={(
                  item: Item,
                  key: string,
                  header: (tools?: ReactNode) => ReactNode,
                  previewPlan: (path: string) => void,
                ) => (
                  <Content
                    previewPlan={previewPlan}
                    item={item}
                    paneKey={key}
                    record={record}
                    createSkill={createSkill}
                    header={header}
                    agents={agents}
                    docs={docs}
                    save={save}
                    open={open}
                  />
                )}
              />
            </div>
            {right && (
              <>
                <div
                  className="side-grip right"
                  onPointerDown={(e) => resize(e, 'right')}
                  onDoubleClick={() => setWidths({ ...widths, right: 244 })}
                />
                <Files
                  docs={docs}
                  focus={focus}
                  open={open}
                  close={() => setRight(false)}
                  create={() => toggle('New file')}
                />
              </>
            )}
          </div>
          {page === 'Overview' && (
            <Overview agents={agents} open={open} space={space} fee={fee} demo={demo} />
          )}
          {page === 'Settings' && (
            <Settings
              {...{
                agents,
                makeMain,
                memberships,
                deleteAgent,
                update,
                space,
                rename,
                theme,
                changeTheme,
                section,
                choose,
                selected,
                select,
                current,
                files,
                setFiles,
                open,
                services,
                setServices,
                setAccounts,
                setDefaultModel,
              }}
              create={() => toggle('New agent')}
            />
          )}
        </div>
        <SpaceDialogs
          dialog={dialog}
          modal={modal}
          toggle={toggle}
          submit={submit}
          value={value}
          type={type}
          hits={hits}
          open={open}
          duplicateSpace={duplicateSpace}
          clean={clean}
          validPath={validPath}
          path={path}
        />
      </div>
    </ModelContext.Provider>
  )
}
