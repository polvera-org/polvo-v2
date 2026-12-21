import { useContext, useMemo, useState } from 'react'
import { CubeIcon, CrownSimpleIcon, UsersIcon, SparkleIcon, KeyIcon, SunIcon, LockIcon } from '@phosphor-icons/react'
import { SpacePrefix, type Agent, type Doc, type Membership, type Open, type SaveFile } from '../../shared/model'
import { CredentialsPanel } from '../credentials/CredentialsPanel'
import type { Selection } from '../credentials/Models'
import { saveSkillFiles } from '../skills/saveSkillFiles'
import { listSkills, type Skill } from '../skills/skill'
import { Skills } from '../skills/Skills'
import { AgentEditor } from './AgentEditor'
import { AgentPicker } from './AgentPicker'
import { AccountSettings } from './AccountSettings'
import { AppearanceSettings } from './AppearanceSettings'
import { SpaceSettings } from './SpaceSettings'
import './settings.css'
import { Button } from '../../ui/Button'

export const sections = ['Space', 'Agents', 'Skills', 'Credentials', 'Appearance', 'Account'] as const
export type Section = (typeof sections)[number]
export type Theme = 'light' | 'dark' | 'system'

const icons = [CubeIcon, UsersIcon, SparkleIcon, KeyIcon, SunIcon, LockIcon]

export type SettingsProps = {
  agents: Agent[]
  update: (agent: Agent, access?: string[]) => Promise<void>
  memberships: (agent: Agent) => Membership[]
  makeMain: (id: string) => void
  deleteAgent: (id: string) => void
  space: string
  rename: (name: string) => void
  theme: Theme
  changeTheme: (theme: Theme) => void
  section: Section
  choose: (section: Section) => void
  create: () => void
  selected: string
  select: (id: string) => void
  current: string
  files: Doc[]
  save: SaveFile
  createFile: (path: string, text?: string) => Promise<unknown>
  open: Open
  setDefaultModel: (selection: Selection) => void
}

export function Settings(props: SettingsProps) {
  const { agents, update, section, choose, current, files, open } = props
  const space = useContext(SpacePrefix)
  const agent = agents.find((a) => a.id === props.selected) ?? agents[0]
  const skills = useMemo(() => listSkills(files), [files])
  const [gitOpen, setGitOpen] = useState(false)
  const saveSkill = (skill: Skill, agentIds?: string[]) => {
    void saveSkillFiles(skill, { ...props, space })
    if (!agentIds) return
    for (const a of agents) {
      const before = a.skills ?? []
      const assigned = agentIds.includes(a.id)
      if (assigned !== before.includes(skill.id))
        void update({ ...a, skills: assigned ? [...before, skill.id] : before.filter((id) => id !== skill.id) })
    }
  }
  return (
    <div className="settings">
      <nav aria-label="Settings sections">
        {sections.map((s, i) => {
          const Icon = icons[i]
          return (
            <Button
              key={s}
              className={section === s ? 'chosen' : ''}
              aria-current={section === s ? 'page' : undefined}
              onClick={() => choose(s)}
            >
              <Icon size={19} />
              {s}
            </Button>
          )
        })}
      </nav>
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
            <AppearanceSettings theme={props.theme} changeTheme={props.changeTheme} />
          )}
          {section === 'Account' && <AccountSettings />}
        </div>
      </div>
    </div>
  )
}
