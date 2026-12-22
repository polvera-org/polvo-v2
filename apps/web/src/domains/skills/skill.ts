import { parse, stringify } from 'yaml'
import type { Resource } from '../../shared/Preferences'
import type { Doc } from '../../shared/model'
import { splitFrontmatter } from '../../shared/markdown/frontmatter'

export type Skill = Resource & {
  body: string
  meta: Record<string, unknown>
  /** The revision it was read at. A new skill has none. */
  revision?: string
  supporting?: Doc[]
}
export function skillSlug(name: string) {
  return name
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, '-')
    .replace(/^-|-$/g, '')
}
export function skillFromFile(doc: Doc): Skill {
  const { yaml, body: rest } = splitFrontmatter(doc.text)
  let meta: Record<string, unknown> = {}
  if (yaml !== undefined) {
    const value = parse(yaml, { maxAliasCount: 0 })
    if (!value || typeof value !== 'object' || Array.isArray(value)) throw Error()
    meta = value
  }
  const body = rest.trimStart()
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
    revision: doc.revision,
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
