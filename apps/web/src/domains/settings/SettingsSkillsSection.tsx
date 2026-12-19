import { Skills } from '../skills/Skills'
import type { SettingsProps } from './Settings'
import type { Skill } from '../skills/Skills'

export function SettingsSkillsSection({
  props,
  skills,
  saveSkill,
}: {
  props: SettingsProps
  skills: Skill[]
  saveSkill: (skill: Skill, ids?: string[]) => void
}) {
  const { agents, files, open } = props
  return <Skills {...{ agents, skills, files, saveSkill, open }} />
}