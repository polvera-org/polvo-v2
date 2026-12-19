import type { Doc, Agent, Open } from '../../shared/model'
import type { Skill } from './Skills'

export type SkillsLibraryProps = {
  agents: Agent[]
  skills: Skill[]
  saveSkill: (skill: Skill, assigned: string[]) => void
  files: Doc[]
  open: Open
}