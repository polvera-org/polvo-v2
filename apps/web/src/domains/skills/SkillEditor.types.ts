import type { Doc, Agent, Open } from '../../shared/model'
import type { Library, Skill } from './Skills'

export type SkillEditorProps = {
  initial?: Skill
  agents: Agent[]
  assignTo?: string
  skills: Skill[]
  save: Library['saveSkill']
  close: () => void
  files: Doc[]
  open: Open
}