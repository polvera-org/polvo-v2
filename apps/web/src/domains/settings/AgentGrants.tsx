import { useContext, useState } from 'react'
import type { Agent, Doc, Open } from '../../shared/model'
import { Grants } from '../../shared/Preferences'
import { BackendContext } from '../backend/BackendProvider'
import { ConnectedServiceEditor } from '../credentials/ConnectedServiceEditor'
import { useCredentials } from '../credentials/useCredentials'
import type { Skill } from '../skills/skill'
import { SkillEditor } from '../skills/SkillEditor'
import type { Section } from './Settings'
import type { Grant } from './unsavedEdits'

/** The skills, projects and service credentials that an agent may use. */
export function AgentGrants({
  agent,
  agents,
  loaded,
  draft,
  tick,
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
  /** False when what the agent has is not known: then there is nothing to choose, also in a list that is open. */
  loaded: boolean
  draft: Agent
  /** Gives an item to the agent or takes it away. Without `on` it does the other of what the draft has. */
  tick: (grant: Grant, id: string, on?: boolean) => void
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
      {loaded && (
        <>
          <Grants
            kind="skill"
            items={skills}
            inspect={changed ? undefined : (id) => open({ kind: 'file', id })}
            ids={draft.skills ?? []}
            toggle={(id) => tick('skills', id)}
            create={() => create('skill')}
          />
          <Grants
            kind="project"
            items={projects.map((p) => ({ id: p.alias, name: p.alias, description: p.missing_hint ?? p.path ?? '' }))}
            ids={draft.projects ?? []}
            toggle={(id) => tick('projects', id)}
            create={() => choose('Space')}
          />
          <Grants
            kind="credential"
            items={services.map((s) => ({ id: s.name, name: s.name, description: `${s.variable} · ${s.origin}` }))}
            ids={draft.credentials ?? []}
            toggle={(id) => tick('credentials', id)}
            create={() => create('credential')}
          />
        </>
      )}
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
            tick('skills', s.id, true)
          }}
          close={() => create(undefined)}
        />
      )}
      {creating === 'credential' && (
        <ConnectedServiceEditor
          status={status}
          save={async (input) => {
            if (!(await saveService(input))) return
            tick('credentials', input.alias, true)
            create(undefined)
          }}
          close={() => create(undefined)}
        />
      )}
    </>
  )
}
