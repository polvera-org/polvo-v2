import { CrownSimpleIcon, PlusIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import { AgentEditor } from './SettingsAgentEditor'
import type { SettingsProps } from './Settings'
import type { Skill } from '../skills/Skills'
import type { Service } from '../credentials/Credentials'

export function SettingsAgentsSection({
  props,
  agent,
  skills,
  saveSkill,
  saveService,
}: {
  props: SettingsProps
  agent: SettingsProps['agents'][number]
  skills: Skill[]
  saveService: (service: Service, ids?: string[]) => void
  saveSkill: (skill: Skill, ids?: string[]) => void
}) {
  const { agents, select, create, deleteAgent, current, memberships, update, open, services, files, choose } = props
  return (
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
        spaces={memberships(agent)}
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
  )
}