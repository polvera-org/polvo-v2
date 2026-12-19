import type { Agent, Doc, Open } from '../../shared/model'
import { ServiceEditor, type Service } from '../credentials/Credentials'
import { SkillEditor, type Skill } from '../skills/Skills'
import { Grants } from '../../shared/Preferences'

export function AgentEditorGrantsAndDialogs({
  agent,
  agents,
  draft,
  patch,
  changed,
  creating,
  create,
  skills,
  services,
  files,
  addSkill,
  addService,
  open,
}: {
  agent: Agent
  agents: Agent[]
  draft: Agent
  patch: (p: Partial<Agent>) => void
  changed: boolean
  creating: 'skill' | 'credential' | undefined
  create: (v: 'skill' | 'credential' | undefined) => void
  skills: Skill[]
  services: Service[]
  files: Doc[]
  addSkill: (s: Skill) => void
  addService: (s: Service) => void
  open: Open
}) {
  return (
    <>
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
    </>
  )
}