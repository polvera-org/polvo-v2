import type { Doc, SaveFile } from '../../shared/model'
import { skillText, type Skill } from './Skills'

/** Shows the skill at once, then writes it and its supporting files. */
export async function saveSkillFiles(
  skill: Skill,
  {
    files,
    setFiles,
    save,
    createFile,
  }: {
    files: Doc[]
    setFiles: (files: Doc[]) => void
    save: SaveFile
    createFile: (path: string, text?: string) => Promise<unknown>
  },
) {
  const text = skillText(skill)
  const existing = files.find((f) => f.path === skill.id)
  const file = { path: skill.id, text, loaded: true }
  setFiles(
    existing
      ? files.map((f) => (f === existing ? file : f))
      : [...files, file, ...(skill.supporting ?? [])],
  )
  if (existing?.revision) await save(skill.id, text)
  else await createFile(skill.id, text)
  for (const extra of skill.supporting ?? []) await createFile(extra.path, extra.text)
}
