import { useContext, useMemo, useState } from 'react'
import {
  CheckIcon,
  CubeIcon,
  CrownSimpleIcon,
  MoonIcon,
  PlusIcon,
  SunIcon,
  UsersIcon,
  KeyIcon,
  MonitorIcon,
  SparkleIcon,
  ArrowUpRightIcon,
} from '@phosphor-icons/react'
import { team, type Agent, type Doc, type Open } from './model'
import { Avatar } from './Avatar'
import { Identity } from './Identity'
import { ModelContext, ModelPicker, sessionMode, type Account, type Selection } from './Models'
import { Credentials, ServiceEditor, type Service } from './Credentials'
import { LiveBackendContext } from './LiveChatPane'
import { LiveCredentialsPanel } from './LiveCredentialsPanel'
import { LiveSpaceGitPanel } from './LiveSpaceGitPanel'
import { Skills, SkillEditor, listSkills, skillText, type Skill } from './Skills'
import { Grants, MarkdownEditor, Sheet } from './Preferences'
import { SearchSelect } from './SearchSelect'
import type { Membership } from './agentSpaces'
import './settings.css'

export const sections = ['Space', 'Agents', 'Skills', 'Credentials', 'Appearance'] as const
export type Section = (typeof sections)[number]
export type Theme = 'light' | 'dark' | 'system'
const icons = [CubeIcon, UsersIcon, SparkleIcon, KeyIcon, SunIcon]
type Props = {
  agents: Agent[]
  update: (a: Agent, access?: string[]) => void
  memberships: (a: Agent) => Membership[]
  makeMain: (id: string) => void
  deleteAgent: (id: string) => void
  space: string
  rename: (v: string) => void
  theme: Theme
  changeTheme: (v: Theme) => void
  section: Section
  choose: (v: Section) => void
  create: () => void
  selected: string
  select: (v: string) => void
  current: string
  files: Doc[]
  setFiles: (f: Doc[]) => void
  open: Open
  setAccounts: (a: Account[]) => void
  services: Service[]
  setServices: (s: Service[]) => void
  setDefaultModel: (s: Selection) => void
}
export function Settings(props: Props) {
  const {
    agents,
    space,
    rename,
    theme,
    changeTheme,
    section,
    choose,
    create,
    selected,
    select,
    current,
    files,
    setFiles,
    open,
    setAccounts,
    services,
    setServices,
    setDefaultModel,
    update,
    makeMain,
    deleteAgent,
  } = props
  const [name, setName] = useState(space)
  const { defaultModel } = useContext(ModelContext)
  const live = useContext(LiveBackendContext)
  const agent = agents.find((a) => a.id === selected) ?? agents[0]
  const skills = useMemo(() => listSkills(files), [files])
  function assign(kind: 'skills' | 'credentials', id: string, ids: string[]) {
    for (const a of agents) {
      const before = a[kind] ?? []
      if (ids.includes(a.id) !== before.includes(id))
        update({ ...a, [kind]: ids.includes(a.id) ? [...before, id] : before.filter((v) => v !== id) })
    }
  }
  function saveSkill(skill: Skill, ids?: string[]) {
    const file = { path: skill.id, text: skillText(skill) }
    setFiles(
      files.some((f) => f.path === skill.id)
        ? files.map((f) => (f.path === skill.id ? file : f))
        : [...files, file, ...(skill.supporting ?? [])],
    )
    if (ids) assign('skills', skill.id, ids)
  }
  function saveService(service: Service, ids?: string[]) {
    setServices(
      services.some((s) => s.id === service.id)
        ? services.map((s) => (s.id === service.id ? service : s))
        : [...services, service],
    )
    if (ids) assign('credentials', service.id, ids)
  }
  return (
    <div className="settings">
      <nav aria-label="Settings sections">
        {sections.map((s, i) => {
          const Icon = icons[i]
          return (
            <button
              key={s}
              className={section === s ? 'chosen' : ''}
              aria-current={section === s ? 'page' : undefined}
              onClick={() => choose(s)}
            >
              <Icon size={19} />
              {s}
            </button>
          )
        })}
      </nav>
      <div className="prefs-scroll" key={section}>
        <div className="prefs">
          <div className="pref-heading settings-title">
            <h1>{section}</h1>
            {section === 'Agents' && agent.id !== agents[0].id && (
              <button
                className="quiet"
                title={`Make ${agent.name} the main agent instead of ${agents[0].name}`}
                onClick={() => makeMain(agent.id)}
              >
                <CrownSimpleIcon size={16} />
                Set as main
              </button>
            )}
          </div>
          {section === 'Space' && (
            <>
              <p>Manage this space and its local workspace preferences.</p>
              <form
                onSubmit={(e) => {
                  e.preventDefault()
                  if (name.trim()) rename(name.trim())
                }}
              >
                <label>
                  Space name
                  <input value={name} onChange={(e) => setName(e.target.value)} />
                </label>
                <button className="primary" disabled={!name.trim() || space === name.trim()}>
                  Save name
                </button>
              </form>
              <section className="pref-group">
                <strong>Space default model</strong>
                <ModelPicker
                  scope="space"
                  value={defaultModel}
                  change={(v, switched) => {
                    if (switched)
                      for (const a of agents) if (a.useDefault) update({ ...a, handoff: Date.now() })
                    setDefaultModel(v)
                  }}
                />
                <p>Used by new agents and agents following the space default.</p>
              </section>
              <h3>Version history</h3>
              <p>
                Automatic checkpoints keep your work together. This preview uses example history and
                doesn’t access your files.
              </p>
              <h3>Git integration</h3>
              {live.status === 'authed' && live.space ? (
                <LiveSpaceGitPanel spaceId={live.space.id} />
              ) : (
                <p>
                  Not connected. Git runs inside the sandbox, outside the service proxy. Agents can use the
                  full authority of the configured Git identity, including pushing and merging. No Git
                  credentials are collected here.
                </p>
              )}
            </>
          )}
          {section === 'Agents' && (
            <>
              <div className="agent-picks">
                {agents.map((a) => (
                  <button
                    key={a.id}
                    className={a.id === agent.id ? 'chosen' : ''}
                    aria-pressed={a.id === agent.id}
                    aria-description={a === agents[0] ? 'Main agent' : undefined}
                    onClick={() => select(a.id)}
                  >
                    <Avatar agent={a} size={27} />
                    {a.name}
                    {a === agents[0] && (
                      <span className="main-badge" aria-hidden="true">
                        <CrownSimpleIcon weight="fill" />
                        Main
                      </span>
                    )}
                  </button>
                ))}
                <button onClick={create}>
                  <PlusIcon />
                  Add agent
                </button>
              </div>
              <AgentEditor
                key={agent.id}
                agent={agent}
                agents={agents}
                deleteAgent={deleteAgent}
                current={current}
                spaces={props.memberships(agent)}
                update={update}
                open={open}
                skills={skills}
                services={services}
                files={files}
                addService={saveService}
                addSkill={saveSkill}
                choose={choose}
              />
            </>
          )}
          {section === 'Skills' && <Skills {...{ agents, skills, files, saveSkill, open }} />}
          {section === 'Credentials' && (
            <>
              {live.status === 'authed' && live.space && (
                <LiveCredentialsPanel spaceId={live.space.id} />
              )}
              <Credentials
                {...{ agents, services, current, saveService, setAccounts }}
                removeService={(s) => {
                  setServices(services.filter((v) => v.id !== s.id))
                  assign('credentials', s.id, [])
                }}
              />
            </>
          )}
          {section === 'Appearance' && (
            <>
              <p>Choose how Polvo looks on this device.</p>
              <div className="theme-grid">
                {(['light', 'dark', 'system'] as const).map((v, i) => {
                  const Icon = [SunIcon, MoonIcon, MonitorIcon][i]
                  return (
                    <button
                      key={v}
                      className={theme === v ? 'chosen' : ''}
                      onClick={() => changeTheme(v)}
                    >
                      <Icon size={26} />
                      {v}
                      {theme === v && <CheckIcon />}
                    </button>
                  )
                })}
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  )
}
function AgentEditor({
  agent,
  agents,
  update,
  open,
  skills,
  services,
  files,
  addService,
  addSkill,
  choose,
  deleteAgent,
  spaces,
  current,
}: Pick<
  Props,
  'agents' | 'update' | 'open' | 'files' | 'services' | 'choose' | 'deleteAgent' | 'current'
> & {
  spaces: Membership[]
  agent: Agent
  skills: Skill[]
  addService: (s: Service) => void
  addSkill: (s: Skill) => void
}) {
  const main = agents[0]
  const isMain = agent.id === main.id
  const [confirming, confirmDelete] = useState(false)
  const [draft, setDraft] = useState(agent),
    [creating, create] = useState<'skill' | 'credential'>(),
    [reset, refresh] = useState(0)
  const { accounts } = useContext(ModelContext)
  const defaultSoul = team.find((a) => a.id === agent.id)?.soul
  const patch = (p: Partial<Agent>) => setDraft((a) => ({ ...a, ...p }))
  const [requested, setAccess] = useState(() => spaces.filter((s) => s.assigned).map((s) => s.id))
  const access = spaces.filter((s) => s.main || requested.includes(s.id)).map((s) => s.id)
  const changed =
    JSON.stringify(agent) !== JSON.stringify(draft) ||
    spaces.some((s) => s.assigned !== access.includes(s.id))
  const soul = `agents/${agent.id}/SOUL.md`
  const save = () => {
    if (!draft.name.trim() || !access.length) return
    const next = { ...draft, name: draft.name.trim() }
    update(next, access)
    setDraft(next)
  }
  return (
    <div
      className="agent-editor"
      onKeyDown={(e) => {
        if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's') {
          e.preventDefault()
          save()
        }
      }}
    >
      <Identity agent={draft} patch={patch} />
      <section className="pref-group">
        <h3>Space access</h3>
        <SearchSelect
          label="Space access"
          placeholder="Search spaces…"
          value={access}
          options={spaces.map((s) => ({
            value: s.id,
            label: s.name,
            disabled: s.main || (access.length === 1 && access.includes(s.id)),
            hint: [s.id === current ? 'Current' : '', s.main ? 'Main agent' : '']
              .filter(Boolean)
              .join(' · '),
          }))}
          change={(id) =>
            setAccess(access.includes(id) ? access.filter((x) => x !== id) : [...access, id])
          }
        />
        <p>
          Identity and personality are shared. Chats, models, skills and credentials stay separate in
          each space.
        </p>
        {!access.includes(current) && (
          <p className="pref-warning">
            Saving will remove this agent from the current space and close its chats here.
          </p>
        )}
      </section>
      <section className="pref-group">
        <div className="pref-heading">
          <h3>Default model</h3>
          <button
            className="pref-link"
            disabled={changed}
            title={changed ? 'Save changes first' : 'Manage providers'}
            onClick={() => choose('Credentials')}
          >
            Manage providers <ArrowUpRightIcon />
          </button>
        </div>
        <ModelPicker
          scope="agent"
          allowDefault
          value={draft}
          agentName={agent.name}
          change={(selection) =>
            patch({
              ...selection,
              handoff:
                sessionMode(agent, accounts) === sessionMode(selection, accounts)
                  ? agent.handoff
                  : Date.now(),
            })
          }
        />
        {draft.handoff !== agent.handoff && (
          <p className="pref-warning">
            Saving switches all of {agent.name}’s conversations to a summary. Some context may be lost.
          </p>
        )}
      </section>
      <section className="pref-group">
        <div className="pref-heading">
          <h3>Personality</h3>
          <span className="spacer" />
          {defaultSoul && draft.soul !== defaultSoul && (
            <button
              className="pref-link"
              onClick={() => {
                patch({ soul: defaultSoul })
                refresh(reset + 1)
              }}
            >
              Restore default
            </button>
          )}
          <button
            className="pref-link"
            disabled={changed}
            title={changed ? 'Save changes first' : soul}
            onClick={() => open({ kind: 'file', id: soul }, false, true)}
          >
            SOUL.md <ArrowUpRightIcon />
          </button>
        </div>
        <MarkdownEditor
          key={reset}
          value={draft.soul}
          label="Personality"
          change={(soul) => patch({ soul })}
        />
        {isMain && (
          <p>
            The main agent coordinates the team. Its built-in workspace operations stay available
            regardless of its personality.
          </p>
        )}
      </section>
      <Grants
        kind="skill"
        items={skills}
        inspect={changed ? undefined : (id) => open({ kind: 'file', id }, false, true)}
        ids={draft.skills ?? []}
        change={(skills) => patch({ skills })}
        create={() => create('skill')}
      />
      <Grants
        kind="credential"
        items={services.map((s) => ({ id: s.id, name: s.name, description: s.origin }))}
        ids={draft.credentials ?? []}
        change={(credentials) => patch({ credentials })}
        create={() => create('credential')}
      />
      {creating === 'skill' && (
        <SkillEditor
          agents={agents}
          assignTo={agent.id}
          skills={skills}
          open={open}
          files={files}
          save={(s) => {
            addSkill(s)
            patch({ skills: [...(draft.skills ?? []), s.id] })
          }}
          close={() => create(undefined)}
        />
      )}
      {creating === 'credential' && (
        <ServiceEditor
          agents={agents}
          assignTo={agent.id}
          save={(s) => {
            addService(s)
            patch({ credentials: [...(draft.credentials ?? []), s.id] })
          }}
          close={() => create(undefined)}
        />
      )}
      <section className="pref-group">
        <div className="pref-heading">
          <p>
            {isMain
              ? 'Choose another main agent before deleting this one.'
              : `Remove ${agent.name} from this space.`}
          </p>
          <button className="danger" disabled={isMain} onClick={() => confirmDelete(true)}>
            Delete agent
          </button>
        </div>
      </section>
      {confirming && !isMain && (
        <Sheet title={`Delete ${agent.name}?`} close={() => confirmDelete(false)}>
          <div className="pref-stack">
            <p>
              This removes the agent and its assignments from this space and closes its chats. Shared
              skills and credentials are kept. This cannot be undone.
            </p>
            <footer className="pref-actions">
              <button className="quiet" onClick={() => confirmDelete(false)}>
                Cancel
              </button>
              <button className="danger" onClick={() => deleteAgent(agent.id)}>
                Delete agent
              </button>
            </footer>
          </div>
        </Sheet>
      )}
      <footer className="agent-save pref-actions">
        {changed && (
          <>
            <small>Unsaved changes</small>
            <span className="spacer" />
            <button
              className="quiet"
              onClick={() => {
                setDraft(agent)
                setAccess(spaces.filter((s) => s.assigned).map((s) => s.id))
                refresh(reset + 1)
              }}
            >
              Cancel
            </button>
          </>
        )}
        <button className="primary" disabled={!changed || !draft.name.trim()} onClick={save}>
          Save changes
        </button>
      </footer>
    </div>
  )
}
