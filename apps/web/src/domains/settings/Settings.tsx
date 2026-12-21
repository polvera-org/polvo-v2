import { useState } from 'react'
import {
  CubeIcon,
  CrownSimpleIcon,
  UsersIcon,
  SparkleIcon,
  KeyIcon,
  SunIcon,
  LockIcon,
} from '@phosphor-icons/react'
import type { LayoutMode } from '../../api'
import type { Agent, Doc, Membership, Open } from '../../shared/model'
import { CredentialsPanel } from '../credentials/CredentialsPanel'
import type { Selection } from '../credentials/Models'
import type { Skill } from '../skills/skill'
import { Skills } from '../skills/Skills'
import { AgentEditor } from './AgentEditor'
import { AgentPicker } from './AgentPicker'
import { AccountSettings } from './AccountSettings'
import { AppearanceSettings } from './AppearanceSettings'
import { SpaceSettings } from './SpaceSettings'
import './settings.css'
import { Button } from '../../ui/Button'
import { Sidebar } from '../../ui/Sidebar'

const sections = [
  ['Space', CubeIcon],
  ['Agents', UsersIcon],
  ['Skills', SparkleIcon],
  ['Credentials', KeyIcon],
  ['Appearance', SunIcon],
  ['Account', LockIcon],
] as const
export type Section = (typeof sections)[number][0]
export type Theme = 'light' | 'dark' | 'system'

export type SettingsProps = {
  agents: Agent[]
  update: (agent: Agent, access?: string[]) => void
  memberships: (agent: Agent) => Membership[]
  makeMain: (id: string) => void
  deleteAgent: (id: string) => void
  space: string
  rename: (name: string) => void
  theme: Theme
  changeTheme: (theme: Theme) => void
  layout: LayoutMode
  changeLayout: (layout: LayoutMode) => void
  section: Section
  choose: (section: Section) => void
  create: () => void
  selected: string
  select: (id: string) => void
  current: string
  files: Doc[]
  skills: Skill[]
  saveSkill: (skill: Skill, assigned?: string[]) => void
  open: Open
  setDefaultModel: (selection: Selection) => void
}

export function Settings(props: SettingsProps) {
  const { agents, update, section, choose, current, files, open, skills, saveSkill } = props
  const agent = agents.find((a) => a.id === props.selected) ?? agents[0]
  const [gitOpen, setGitOpen] = useState(false)
  const friendly = props.layout === 'friendly'
  // In friendly, Skills is a page of its own.
  const shown = friendly ? sections.filter(([s]) => s !== 'Skills') : sections
  return (
    <div className="settings">
      <Sidebar as="nav" name="settings" width={218} min={150} max={320} aria-label="Settings sections">
        {shown.map(([s, Icon]) => (
          <Button
            key={s}
            className={section === s ? 'chosen' : ''}
            aria-current={section === s ? 'page' : undefined}
            onClick={() => choose(s)}
          >
            <Icon size={19} />
            {s}
          </Button>
        ))}
      </Sidebar>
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
              friendly={friendly}
              spaceId={current}
              space={props.space}
              rename={props.rename}
              agents={agents}
              update={update}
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
                key={agent.id}
                agent={agent}
                agents={agents}
                deleteAgent={props.deleteAgent}
                current={current}
                spaces={props.memberships(agent)}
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
            <Skills agents={agents} skills={skills} files={files} saveSkill={saveSkill} open={open} />
          )}
          {section === 'Credentials' && (
            <CredentialsPanel spaceId={current} agents={agents} gitOpen={gitOpen} setGitOpen={setGitOpen} />
          )}
          {section === 'Appearance' && (
            <AppearanceSettings
              theme={props.theme}
              changeTheme={props.changeTheme}
              layout={props.layout}
              changeLayout={props.changeLayout}
            />
          )}
          {section === 'Account' && <AccountSettings />}
        </div>
      </div>
    </div>
  )
}
