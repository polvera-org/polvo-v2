import { AgentEditorBody } from './AgentEditorBody'

export type AgentEditorProps = {
  agents: import('../../shared/model').Agent[]
  update: (a: import('../../shared/model').Agent, access?: string[]) => void
  deleteAgent: (id: string) => void
  open: import('../../shared/model').Open
  current: string
  choose: (v: import('./Settings').Section) => void
  agent: import('../../shared/model').Agent
  skills: import('../skills/Skills').Skill[]
  services: import('../credentials/Credentials').Service[]
  files: import('../../shared/model').Doc[]
  addService: (s: import('../credentials/Credentials').Service) => void
  addSkill: (s: import('../skills/Skills').Skill) => void
  spaces: import('../../shared/agentSpaces').Membership[]
}

export function AgentEditor(props: AgentEditorProps) {
  return <AgentEditorBody {...props} />
}