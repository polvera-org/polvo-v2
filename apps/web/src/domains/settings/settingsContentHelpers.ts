import { skillText, type Skill } from '../skills/Skills'
import type { Agent, Doc } from '../../shared/model'
import type { Service } from '../credentials/Credentials'

export function assignSkillOrCredential(
  agents: Agent[],
  kind: 'skills' | 'credentials',
  id: string,
  ids: string[],
  update: (a: Agent, access?: string[]) => void,
) {
  for (const a of agents) {
    const before = a[kind] ?? []
    if (ids.includes(a.id) !== before.includes(id))
      update({ ...a, [kind]: ids.includes(a.id) ? [...before, id] : before.filter((v) => v !== id) })
  }
}

export function persistSkill(files: Doc[], skill: Skill, setFiles: (f: Doc[]) => void) {
  const file = { path: skill.id, text: skillText(skill), loaded: true }
  setFiles(
    files.some((f) => f.path === skill.id)
      ? files.map((f) => (f.path === skill.id ? file : f))
      : [...files, file, ...(skill.supporting ?? [])],
  )
}

export async function persistSpaceSkill(
  files: Doc[],
  skill: Skill,
  save?: (path: string, text: string) => unknown,
  createFile?: (path: string, text?: string) => Promise<unknown>,
) {
  const text = skillText(skill)
  const existing = files.find((file) => file.path === skill.id)
  if (existing?.revision && save) await save(skill.id, text)
  else if (createFile) await createFile(skill.id, text)
  else if (save) await save(skill.id, text)
  for (const extra of skill.supporting ?? []) {
    if (createFile) await createFile(extra.path, extra.text)
    else if (save) await save(extra.path, extra.text)
  }
}

export function persistService(services: Service[], service: Service, setServices: (s: Service[]) => void) {
  setServices(
    services.some((s) => s.id === service.id)
      ? services.map((s) => (s.id === service.id ? service : s))
      : [...services, service],
  )
}