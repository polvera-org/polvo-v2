import { describe, expect, it } from 'vitest'
import type { Agent } from '../../shared/model'
import { applyLiveActivity } from './overviewActivity'

const polvo: Agent = {
  id: 'polvo',
  name: 'Polvo',
  role: 'Orchestrator',
  color: '#000',
  status: 'idle',
  model: 'subq',
  soul: '',
}

describe('applyLiveActivity', () => {
  it('marks working and waiting agents from the usage snapshot', () => {
    const next = applyLiveActivity([polvo, { ...polvo, id: 'milo', name: 'Milo' }], {
      v: 1,
      space_id: 's1',
      total_input_tokens: 0,
      total_output_tokens: 0,
      total_reported_cost_nanousd: 0,
      monthly_subscription_cents: 0,
      active_runs: 1,
      records: [],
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
