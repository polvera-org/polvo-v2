import { describe, expect, it } from 'vitest'
import { skillFolderId, skillUiId } from './Skills'
import { agentPatchFromDraft, mapAgentDetail } from '../agents/mapAgentDetail'
import type { AgentDetail } from '../../api'

describe('skill grant IDs', () => {
  it('maps folder IDs to skill files and back', () => {
    expect(skillUiId('starter')).toBe('skills/starter/SKILL.md')
    expect(skillFolderId('skills/starter/SKILL.md')).toBe('starter')
    expect(skillUiId('skills/starter/SKILL.md')).toBe('skills/starter/SKILL.md')
  })

  it('keeps Settings grants aligned with agent.yaml folder IDs', () => {
    const detail = {
      id: 'polvo',
      name: 'Polvo',
      role: 'Orchestrator',
      color: '#48cae4',
      skills: ['starter'],
    } as AgentDetail
    const agent = mapAgentDetail(detail)
    expect(agent.skills).toEqual(['skills/starter/SKILL.md'])
    expect(agentPatchFromDraft(agent).skills).toEqual(['starter'])
  })
})
