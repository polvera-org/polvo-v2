import type { AgentEditorProps } from './SettingsAgentEditor'
import { Identity } from '../agents/Identity'
import { AgentEditorAccessSection } from './AgentEditorAccessSection'
import { AgentEditorModelSection } from './AgentEditorModelSection'
import { AgentEditorPersonalitySection } from './AgentEditorPersonalitySection'
import { AgentEditorGrantsAndDialogs } from './AgentEditorGrantsAndDialogs'
import { AgentEditorDeleteSection } from './AgentEditorDeleteSection'
import { AgentEditorSaveFooter } from './AgentEditorSaveFooter'
import { useAgentEditorDraft } from './useAgentEditorDraft'

export function AgentEditorBody(props: AgentEditorProps) {
  const { agent, agents, update, open, skills, services, files, addService, addSkill, choose, deleteAgent, spaces, current } =
    props
  const main = agents[0]
  const isMain = agent.id === main.id
  const draftState = useAgentEditorDraft(agent, spaces)
  const { draft, patch, access, setAccess, changed, soul, defaultSoul, reset, refresh, creating, create, confirming, confirmDelete, setDraft } =
    draftState
  const save = () => {
    if (!draft.name.trim() || !access.length) return
    const next = { ...draft, name: draft.name.trim() }
    update(next, access)
    setDraft(next)
  }
  return (
    <div
      className="agent-editor"
      onKeyDown={(e) => {
        if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's') {
          e.preventDefault()
          save()
        }
      }}
    >
      <Identity agent={draft} patch={patch} />
      <AgentEditorAccessSection spaces={spaces} current={current} access={access} setAccess={setAccess} />
      <AgentEditorModelSection agent={agent} draft={draft} patch={patch} changed={changed} choose={choose} />
      <AgentEditorPersonalitySection
        agent={agent}
        draft={draft}
        patch={patch}
        isMain={isMain}
        defaultSoul={defaultSoul}
        reset={reset}
        refresh={refresh}
        changed={changed}
        soul={soul}
        open={open}
      />
      <AgentEditorGrantsAndDialogs
        agent={agent}
        agents={agents}
        draft={draft}
        patch={patch}
        changed={changed}
        creating={creating}
        create={create}
        skills={skills}
        services={services}
        files={files}
        addSkill={addSkill}
        addService={addService}
        open={open}
      />
      <AgentEditorDeleteSection agent={agent} isMain={isMain} confirming={confirming} confirmDelete={confirmDelete} deleteAgent={deleteAgent} />
      <AgentEditorSaveFooter
        agent={agent}
        draft={draft}
        changed={changed}
        reset={reset}
        refresh={refresh}
        spaces={spaces}
        setDraft={setDraft}
        setAccess={setAccess}
        save={save}
      />
    </div>
  )
}