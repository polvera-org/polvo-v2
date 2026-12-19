import { useContext, useMemo, useState } from 'react'
import { CubeIcon, CrownSimpleIcon, UsersIcon, SparkleIcon, KeyIcon, SunIcon } from '@phosphor-icons/react'
import { ModelContext } from '../credentials/Models'
import { BackendContext } from '../chat/ChatPane'
import { listSkills, type Skill } from '../skills/Skills'
import {
  assignSkillOrCredential,
  persistSpaceSkill,
  persistService,
  persistSkill,
} from './settingsContentHelpers'
import type { Service } from '../credentials/Credentials'
import './settings.css'
import { sections, type Section, type SettingsProps } from './Settings'
import { SettingsSectionPanel } from './SettingsSectionPanel'

const icons = [CubeIcon, UsersIcon, SparkleIcon, KeyIcon, SunIcon]

function SettingsNav({
  section,
  choose,
}: {
  section: Section
  choose: (v: Section) => void
}) {
  return (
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
  )
}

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
    save,
    createFile,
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
  const live = useContext(BackendContext)
  const agent = agents.find((a) => a.id === selected) ?? agents[0]
  const skills = useMemo(() => listSkills(files), [files])
  const assign = (kind: 'skills' | 'credentials', id: string, ids: string[]) =>
    assignSkillOrCredential(agents, kind, id, ids, update)
  const saveSkill = (skill: Skill, ids?: string[]) => {
    persistSkill(files, skill, setFiles)
    if (live.status === 'authed') void persistSpaceSkill(files, skill, save, createFile)
    if (ids) assign('skills', skill.id, ids)
  }
  const saveService = (service: Service, ids?: string[]) => {
    persistService(services, service, setServices)
    if (ids) assign('credentials', service.id, ids)
  }
  return (
    <div className="settings">
      <SettingsNav section={section} choose={choose} />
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
