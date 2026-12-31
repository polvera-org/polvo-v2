import { useContext } from 'react'
import { SpacePrefix, type Agent, type Doc, type Open, type SaveFile } from '../../shared/model'
import { setDraft } from '../files/drafts'
import { forgetTicks } from '../settings/unsavedEdits'
import { saveSkillFiles } from './saveSkillFiles'
import type { Skill } from './skill'

/** Every file of a skill. SKILL.md is last, so a delete that fails halfway leaves the skill in the list. */
export function skillFilePaths(skill: Skill, docs: Doc[]): string[] {
  const folder = skill.id.slice(0, skill.id.lastIndexOf('/') + 1)
  const others = docs.map((d) => d.path).filter((path) => path.startsWith(folder) && path !== skill.id)
  return [...others, skill.id]
}

/** Changes to the skills of one space, and to the agents that have them. */
export function useSkillActions(deps: {
  spaceId: string
  agents: Agent[]
  docs: Doc[]
  update: (agent: Agent) => Promise<void>
  save: SaveFile
  createFile: (path: string, text?: string) => Promise<unknown>
  deleteFile: (path: string) => Promise<void>
  open: Open
}) {
  const { spaceId, agents, docs, update, deleteFile } = deps
  const space = useContext(SpacePrefix)

  const saveSkill = async (skill: Skill, agentIds?: string[]) => {
    await saveSkillFiles(skill, { ...deps, space })
    if (!agentIds) return
    for (const a of agents) {
      const before = a.skills ?? []
      const assigned = agentIds.includes(a.id)
      if (assigned !== before.includes(skill.id))
        await update({
          ...a,
          skills: assigned ? [...before, skill.id] : before.filter((id) => id !== skill.id),
        })
    }
  }

  const deleteSkill = async (skill: Skill) => {
    for (const a of agents)
      if (a.skills?.includes(skill.id))
        await update({ ...a, skills: a.skills.filter((id) => id !== skill.id) })
    for (const path of skillFilePaths(skill, docs)) {
      await deleteFile(path)
      // A draft that stays would keep the file in the list.
      setDraft(space, path, null)
    }
    forgetTicks(spaceId, 'skills', skill.id)
  }

  return { saveSkill, deleteSkill }
}
