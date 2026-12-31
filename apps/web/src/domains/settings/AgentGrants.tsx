import { useContext, useState } from 'react'
import type { Agent, Doc, Open } from '../../shared/model'
import { Grants } from '../../shared/Preferences'
import { BackendContext } from '../backend/BackendProvider'
import { ConnectedServiceEditor } from '../credentials/ConnectedServiceEditor'
import { useCredentials } from '../credentials/useCredentials'
import type { Skill } from '../skills/skill'
import { SkillEditor } from '../skills/SkillEditor'
import type { Section } from './Settings'

/** The skills, projects and service credentials that an agent may use. */
export function AgentGrants({
  agent,
  agents,
  draft,
  patch,
  changed,
  spaceId,
  skills,
  files,
  addSkill,
  open,
  choose,
}: {
  agent: Agent
  agents: Agent[]
  draft: Agent
  patch: (p: Partial<Agent>) => void
  changed: boolean
  spaceId: string
  skills: Skill[]
  files: Doc[]
  addSkill: (skill: Skill) => void
  open: Open
  choose: (section: Section) => void
}) {
  const [creating, create] = useState<'skill' | 'credential'>()
  const { projects } = useContext(BackendContext)
  const { services, status, saveService } = useCredentials(spaceId)
  return (
    <>
      <Grants
        kind="skill"
        items={skills}
        inspect={changed ? undefined : (id) => open({ kind: 'file', id })}
        ids={draft.skills ?? []}
        change={(skills) => patch({ skills })}
        create={() => create('skill')}
      />
      <Grants
        kind="project"
        items={projects.map((p) => ({ id: p.alias, name: p.alias, description: p.missing_hint ?? p.path ?? '' }))}
        ids={draft.projects ?? []}
        change={(projects) => patch({ projects })}
        create={() => choose('Space')}
      />
      <Grants
        kind="credential"
        items={services.map((s) => ({ id: s.name, name: s.name, description: `${s.variable} · ${s.origin}` }))}
        ids={draft.credentials ?? []}
        change={(credentials) => patch({ credentials })}
        create={() => create('credential')}
      />
      {status && <p role="status">{status}</p>}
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
        <ConnectedServiceEditor
          status={status}
          save={async (input) => {
            if (!(await saveService(input))) return
            patch({ credentials: [...new Set([...(draft.credentials ?? []), input.alias])] })
            create(undefined)
          }}
          close={() => create(undefined)}
        />
      )}
    </>
  )
}
