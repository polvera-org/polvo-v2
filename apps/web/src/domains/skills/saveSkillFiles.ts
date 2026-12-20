import type { Open, SaveFile } from '../../shared/model'
import { setDraft } from '../files/drafts'
import { skillText, type Skill } from './skill'

/** Writes the skill and its supporting files. A refused save becomes a draft in the opened file. */
export async function saveSkillFiles(
  skill: Skill,
  {
    space,
    save,
    createFile,
    open,
  }: {
    space: string
    save: SaveFile
    createFile: (path: string, text?: string) => Promise<unknown>
    open: Open
  },
) {
  const text = skillText(skill)
  const revision = skill.revision ?? ''
  const result = await save(skill.id, text, revision)
  if (!result.ok) {
    setDraft(space, skill.id, { text, revision })
    open({ kind: 'file', id: skill.id }, false, true)
    return
  }
  for (const extra of skill.supporting ?? []) await createFile(extra.path, extra.text)
}
