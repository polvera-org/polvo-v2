import { expect, it } from 'vitest'
import type { SpaceUsageSummaryResponse } from '../../api'
import { agentRows } from './agentRows'
import { activity, agent, AGENTS, at, change, task } from './testActivity'

const active = { agent_id: 'nina', thread_id: 't1', run_id: 'r1', task: 'Do the menu', started_at: at(16) }
const usage = (more: Partial<SpaceUsageSummaryResponse>) =>
  ({ active_agents: [], waiting_agents: [], accounts: [], ...more }) as unknown as SpaceUsageSummaryResponse

it('puts who works first, then who has most to do', () => {
  const agents = [...AGENTS, agent('rui', 'Rui')]
  const tasks = [task('a', 'todo', { assignee: 'rui' }), task('b', 'done', { assignee: 'polvo' })]
  const rows = agentRows(agents, usage({ active_agents: [active] } as never), tasks, null)
  expect(rows.map(({ agent, state, assigned }) => [agent.id, state, assigned])).toEqual([
    ['nina', 'working', 0],
    ['rui', 'free', 1],
    ['polvo', 'free', 0],
  ])
  expect(rows[1]).toMatchObject({ next: 'a' })
})

it('names the task that a turn moved, and else what was asked', () => {
  const now = (task_changes: ReturnType<typeof change>[]) =>
    agentRows(AGENTS, usage({ active_agents: [active] } as never), [], activity({ task_changes }))[0]
  expect(now([])).toMatchObject({ now: 'Do the menu', since: Date.parse(at(16)) })
  expect(now([change('Fix the menu', 'doing', at(16), { run_id: 'r1' })])).toMatchObject({ now: 'Fix the menu' })
})
