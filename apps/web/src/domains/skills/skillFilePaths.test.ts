import { expect, it } from 'vitest'
import type { Skill } from './skill'
import { skillFilePaths } from './useSkillActions'

it('lists every file of one skill, with SKILL.md last', () => {
  const skill: Skill = { id: 'skills/research/SKILL.md', name: 'Research', description: '', body: '', meta: {} }
  const docs = [
    'skills/research/SKILL.md',
    'skills/research/checklist.md',
    'skills/research/references/sources.md',
    'skills/research-2/SKILL.md',
    'wiki/skills/research/note.md',
  ].map((path) => ({ path, text: '' }))
  expect(skillFilePaths(skill, docs)).toEqual([
    'skills/research/checklist.md',
    'skills/research/references/sources.md',
    'skills/research/SKILL.md',
  ])
})
