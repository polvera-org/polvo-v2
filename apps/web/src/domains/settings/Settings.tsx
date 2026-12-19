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
import type { Agent, Doc, Open } from '../../shared/model'
import { Avatar } from '../../shared/Avatar'
import { ModelContext, ModelPicker, type Account, type Selection } from '../credentials/Models'
import { Credentials, type Service } from '../credentials/Credentials'
import { LiveBackendContext } from '../chat/LiveChatPane'
import { LiveCredentialsPanel } from '../credentials/LiveCredentialsPanel'
import { LiveSpaceGitPanel } from '../credentials/LiveSpaceGitPanel'
import { Skills, listSkills, skillText, type Skill } from '../skills/Skills'
import type { Membership } from '../../shared/agentSpaces'
import './settings.css'
import { AgentEditor } from './SettingsAgentEditor'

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
