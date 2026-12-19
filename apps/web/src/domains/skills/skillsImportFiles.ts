import type { Doc } from '../../shared/model'
import { skillFromFile, type Skill } from './Skills'

export async function importSkillFiles(selected: File[]): Promise<Skill & { supporting?: Doc[] }> {
  if (!selected.length) throw Error()
  const relative = (file: File) => file.webkitRelativePath.split('/').slice(1).join('/')
  const file = selected.find((f) => !f.webkitRelativePath || relative(f) === 'SKILL.md')
  if (!file || selected.length > 100 || selected.reduce((n, f) => n + f.size, 0) > 512000) throw Error()
  const imported = skillFromFile({
    path: `skills/${file.webkitRelativePath.split('/')[0] || file.name.replace(/\.md$/i, '')}/SKILL.md`,
    text: await file.text(),
  })
  const supporting: Doc[] = []
  for (const f of selected) {
    if (f === file) continue
    const path = relative(f)
    if (!/^(references|scripts|assets)\//.test(path) || path.split('/').some((p) => p.startsWith('.'))) continue
    const text = new TextDecoder('utf-8', { fatal: true }).decode(await f.arrayBuffer())
    if (text.includes('\0')) throw Error()
    supporting.push({ path, text })
  }
  return { ...imported, id: '', supporting }
}