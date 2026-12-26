import { describe, expect, it } from 'vitest'
import type { AgentDetail, ThreadInfo } from '../../api'
import { renamedAgents } from './renamedAgents'

/** A space with these agents, and with chats written as `chat: agent`. */
const team = (agents: string[], chats: Record<string, string> = {}) => ({
  id: 'space',
  agents: agents.map((id) => ({ id }) as AgentDetail),
  threads: Object.entries(chats).map(([id, agent_id]) => ({ id, agent_id }) as ThreadInfo),
})

describe('renamed agents', () => {
  it('knows an agent by its chats, also when others come and go', () => {
    const before = team(['polvo', 'brain', 'ada'], { t1: 'polvo', t2: 'space:brain', t3: 'ada' })
    const after = team(['nexo', 'polvo', 'vero'], { t1: 'polvo', t2: 'space:nexo', t3: 'ada' })
    expect(renamedAgents(before, after)).toEqual([{ from: 'brain', to: 'nexo' }])
  })

  it('knows an agent without chats when one went and one came', () => {
    expect(renamedAgents(team(['polvo', 'brain']), team(['polvo', 'nexo']))).toEqual([
      { from: 'brain', to: 'nexo' },
    ])
    expect(renamedAgents(team(['brain', 'ada']), team(['nexo', 'vero']))).toEqual([])
  })

  it('takes no new agent for one that was deleted', () => {
    const before = team(['polvo', 'brain'], { t1: 'brain' })
    expect(renamedAgents(before, team(['polvo', 'nexo'], { t1: 'brain' }))).toEqual([])
    expect(renamedAgents(before, team(['polvo'], { t1: 'brain' }))).toEqual([])
  })
})
