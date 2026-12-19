import { useContext, useMemo, useState } from 'react'
import { CubeIcon, CrownSimpleIcon, UsersIcon, SparkleIcon, KeyIcon, SunIcon } from '@phosphor-icons/react'
import { ModelContext } from '../credentials/Models'
import { LiveBackendContext } from '../chat/LiveChatPane'
import { listSkills, type Skill } from '../skills/Skills'
import { assignSkillOrCredential, persistService, persistSkill } from './settingsContentHelpers'
import type { Service } from '../credentials/Credentials'
import './settings.css'
import { sections, type SettingsProps } from './Settings'
import { SettingsSectionPanel } from './SettingsSectionPanel'

const icons = [CubeIcon, UsersIcon, SparkleIcon, KeyIcon, SunIcon]

export function SettingsContent(props: SettingsProps) {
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
  const assign = (kind: 'skills' | 'credentials', id: string, ids: string[]) =>
    assignSkillOrCredential(agents, kind, id, ids, update)
  const saveSkill = (skill: Skill, ids?: string[]) => {
    persistSkill(files, skill, setFiles)
    if (ids) assign('skills', skill.id, ids)
  }
  const saveService = (service: Service, ids?: string[]) => {
    persistService(services, service, setServices)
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
          <SettingsSectionPanel
            section={section}
            props={props}
            name={name}
            setName={setName}
            agent={agent}
            skills={skills}
            saveSkill={saveSkill}
            saveService={saveService}
            assign={assign}
            liveAuthed={live.status === 'authed'}
            liveSpaceId={live.space?.id ?? null}
            defaultModel={defaultModel}
          />
        </div>
      </div>
    </div>
  )
}
