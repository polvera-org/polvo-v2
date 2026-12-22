import { describe, expect, it } from 'vitest'
import type { Agent } from '../../shared/model'
import { applyActivity } from './overviewActivity'

const polvo: Agent = {
  id: 'polvo',
  name: 'Polvo',
  role: 'Orchestrator',
  color: '#000',
  status: 'idle',
  model: 'subq',
  soul: '',
}

describe('applyActivity', () => {
  it('marks working and waiting agents from the usage snapshot', () => {
    const next = applyActivity([polvo, { ...polvo, id: 'milo', name: 'Milo' }], {
      v: 1,
      space_id: 's1',
      month_start: '2026-12-01T00:00:00.000Z',
      month_new_input_tokens: 0,
      month_cache_tokens: 0,
      month_output_tokens: 0,
      month_reported_cost_nanousd: 0,
      providers_without_cost: [],
      active_runs: 1,
      active_agents: [
        {
          agent_id: 'milo',
          thread_id: 't2',
          run_id: 'r2',
          status: 'running',
          task: 'Design page',
        },
      ],
      waiting_agents: [
        {
          agent_id: 'polvo',
          thread_id: 't1',
          run_id: 'plan1',
          status: 'waiting_for_children',
          task: 'Launch',
        },
      ],
    })
    expect(next.find((a) => a.id === 'milo')?.status).toBe('working')
    expect(next.find((a) => a.id === 'polvo')?.status).toBe('attention')
  })
})
