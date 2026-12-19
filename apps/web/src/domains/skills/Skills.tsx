import { parse, stringify } from 'yaml'
import { type Resource } from '../../shared/Preferences'
import type { Doc, Agent, Open } from '../../shared/model'

export type Skill = Resource & { body: string; meta: Record<string, unknown>; supporting?: Doc[] }
export type Library = {
  skills: Skill[]
  saveSkill: (skill: Skill, assigned: string[]) => void
  files: Doc[]
  open: Open
  agents: Agent[]
}
export function skillSlug(name: string) {
  return name
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, '-')
    .replace(/^-|-$/g, '')
}
export function skillFromFile(doc: Doc): Skill {
  const match = doc.text.match(/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/)
  let meta: Record<string, unknown> = {}
  if (match) {
    const value = parse(match[1], { maxAliasCount: 0 })
    if (!value || typeof value !== 'object' || Array.isArray(value)) throw Error()
    meta = value
  }
  const body = doc.text.slice(match?.[0].length ?? 0).trimStart()
  const title = body.match(/^# (.+)$/m)?.[1]
  return {
    id: doc.path,
    name: typeof meta.name === 'string' ? meta.name : title || doc.path.split('/')[1],
    description:
      typeof meta.description === 'string'
        ? meta.description
        : (body
            .split('\n')
            .find((l) => l.trim() && !l.startsWith('#'))
            ?.slice(0, 160) ?? ''),
    body,
    meta,
  }
}
export function skillText(skill: Skill) {
  return `---\n${stringify({ ...skill.meta, name: skill.name, description: skill.description })}---\n\n${skill.body}`
}
export function skillUiId(id: string) {
  if (/^skills\/[^/]+\/SKILL\.md$/i.test(id)) return id
  return `skills/${id}/SKILL.md`
}
export function skillFolderId(id: string) {
  const match = /^skills\/([^/]+)\/SKILL\.md$/i.exec(id)
  return match ? match[1] : id
}
export function listSkills(files: Doc[]) {
  return files
    .filter((f) => /^skills\/[^/]+\/SKILL\.md$/.test(f.path))
    .map((f) => {
      try {
        return skillFromFile(f)
      } catch {
        return {
          id: f.path,
          name: f.path.split('/')[1],
          description: 'Invalid YAML · Open file to repair',
          meta: {},
          body: f.text,
          invalid: true,
        }
      }
    })
}
export { SkillEditor } from './SkillEditor'
import { SkillsLibrary } from './SkillsLibrary'
import type { SkillsLibraryProps } from './Skills.types'

export function Skills(props: SkillsLibraryProps) {
  return <SkillsLibrary {...props} />
}
