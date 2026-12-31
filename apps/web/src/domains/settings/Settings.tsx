import { useEffect, useRef, useState } from 'react'
import {
  CubeIcon,
  CrownSimpleIcon,
  DesktopIcon,
  UsersIcon,
  SparkleIcon,
  KeyIcon,
  PuzzlePieceIcon,
  ScrollIcon,
  SunIcon,
  LockIcon,
} from '@phosphor-icons/react'
import type { Agent, Doc, Membership, Open } from '../../shared/model'
import { CredentialsPanel } from '../credentials/CredentialsPanel'
import type { Selection } from '../credentials/Models'
import type { Skill } from '../skills/skill'
import { Skills } from '../skills/Skills'
import { Extensions } from '../extensions/Extensions'
import { LogsPage } from '../logs/LogsPage'
import { ArmsSettings } from '../arms/ArmsSettings'
import { AgentEditor } from './AgentEditor'
import { AgentPicker } from './AgentPicker'
import { AccountSettings } from './AccountSettings'
import { AppearanceSettings } from './AppearanceSettings'
import { SpaceSettings } from './SpaceSettings'
import type { Tick } from './unsavedEdits'
import './settings.css'
import { Button } from '../../ui/Button'
import { Sidebar } from '../../ui/Sidebar'

const sections = [
  ['Space', CubeIcon],
  ['Agents', UsersIcon],
  ['Skills', SparkleIcon],
  ['Credentials', KeyIcon],
  ['Extensions', PuzzlePieceIcon],
  ['Arms', DesktopIcon],
  ['Logs', ScrollIcon],
  ['Appearance', SunIcon],
  ['Account', LockIcon],
] as const
export type Section = (typeof sections)[number][0]
export type Theme = 'light' | 'dark' | 'system'

export type SettingsProps = {
  agents: Agent[]
  /** False when only the names of the agents are known, not their settings. */
  loaded: boolean
  update: (agent: Agent, ticks: Tick[]) => Promise<boolean>
  memberships: (agent: Agent) => Membership[]
  makeMain: (id: string) => void
  /** Rejects when the server keeps the agent. */
  deleteAgent: (id: string) => Promise<void>
  fail: (message: string) => void
  openChat: (thread: string) => void
  space: string
  rename: (name: string) => void
  theme: Theme
  changeTheme: (theme: Theme) => void
  section: Section
  choose: (section: Section) => void
  create: () => void
  selected: string
  select: (id: string) => void
  /** What stays the same of an agent when it gets another id. */
  editorKey: (id: string) => string
  current: string
  files: Doc[]
  skills: Skill[]
  saveSkill: (skill: Skill, assigned?: string[]) => void
  deleteSkill: (skill: Skill) => Promise<void>
  open: Open
  setDefaultModel: (selection: Selection) => void
  /** The provider whose editor opens at once. */
  provider?: string
  providerOpened: () => void
  /** Logs shows its list or a turn, not both. */
  narrow: boolean
  /** The turn that Logs shows, after the ones that led to it. */
  trail: string[]
  setTrail: (trail: string[]) => void
}

export function Settings(props: SettingsProps) {
  const { agents, update, section, choose, current, files, open, skills, saveSkill } = props
  const agent = agents.find((a) => a.id === props.selected) ?? agents[0]
  const [gitOpen, setGitOpen] = useState(false)
  // On a phone the sections are one row that scrolls: a section that is chosen comes into view, once.
  const chosen = useRef<HTMLButtonElement>(null)
  const shown = useRef(section)
  useEffect(() => {
    chosen.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    // A button inside a section led here, and went with it. The focus goes on from the new section.
    if (shown.current !== section && document.activeElement === document.body) chosen.current?.focus()
    shown.current = section
  }, [section])
  return (
    <div className="settings">
      <Sidebar as="nav" name="settings" width={218} min={150} max={320} aria-label="Settings sections">
        {sections.map(([s, Icon]) => (
          <Button
            key={s}
            className={section === s ? 'chosen' : ''}
            aria-current={section === s ? 'page' : undefined}
            ref={section === s ? chosen : undefined}
            onClick={() => choose(s)}
          >
            <Icon size={19} />
            {s}
          </Button>
        ))}
      </Sidebar>
      {section === 'Logs' ? (
        <LogsPage
          key={current}
          narrow={props.narrow}
          spaceId={current}
          agents={agents}
          trail={props.trail}
          setTrail={props.setTrail}
          open={open}
        />
      ) : (
        <div className="prefs-scroll" key={section}>
          <div className="prefs">
            <div className="pref-heading settings-title">
              <h1>{section}</h1>
              {section === 'Agents' && agent.id !== agents[0].id && (
                <Button
                  variant="quiet"
                  title={`Make ${agent.name} the main agent instead of ${agents[0].name}`}
                  onClick={() => props.makeMain(agent.id)}
                >
                  <CrownSimpleIcon size={16} />
                  Set as main
                </Button>
              )}
            </div>
            {section === 'Space' && (
              <SpaceSettings
                spaceId={current}
                space={props.space}
                rename={props.rename}
                setDefaultModel={props.setDefaultModel}
                openGitAccount={() => {
                  setGitOpen(true)
                  choose('Credentials')
                }}
              />
            )}
            {section === 'Agents' && (
              <>
                <AgentPicker agents={agents} selected={agent.id} select={props.select} create={props.create} />
                <AgentEditor
                  key={props.editorKey(agent.id)}
                  agent={agent}
                  agents={agents}
                  deleteAgent={props.deleteAgent}
                  fail={props.fail}
                  openChat={props.openChat}
                  current={current}
                  spaces={props.memberships(agent)}
                  loaded={props.loaded}
                  update={update}
                  open={open}
                  skills={skills}
                  files={files}
                  addSkill={saveSkill}
                  choose={choose}
                />
              </>
            )}
            {section === 'Skills' && (
              <Skills
                agents={agents}
                skills={skills}
                files={files}
                saveSkill={saveSkill}
                deleteSkill={props.deleteSkill}
                open={open}
              />
            )}
            {section === 'Credentials' && (
              <CredentialsPanel
                spaceId={current}
                agents={agents}
                gitOpen={gitOpen}
                setGitOpen={setGitOpen}
                provider={props.provider}
                providerOpened={props.providerOpened}
              />
            )}
            {section === 'Extensions' && (
              <Extensions key={current} spaceId={current} agents={agents} files={files} open={open} />
            )}
            {section === 'Arms' && <ArmsSettings space={{ id: current, name: props.space }} />}
            {section === 'Appearance' && (
              <AppearanceSettings theme={props.theme} changeTheme={props.changeTheme} />
            )}
            {section === 'Account' && <AccountSettings />}
          </div>
        </div>
      )}
    </div>
  )
}
