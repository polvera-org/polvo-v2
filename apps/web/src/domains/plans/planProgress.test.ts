import { describe, expect, it } from 'vitest'
import type { Flow } from './flow'
import { flowPercent, planPercent } from './planProgress'

const flow: Flow = {
  title: 'Launch',
  tasks: [
    {
      id: 'scope',
      title: 'Scope',
      phase: 'plan',
      agent: 'polvo',
      depends_on: [],
      rank: 0,
      state: 'Waiting',
    },
    {
      id: 'build',
      title: 'Build',
      phase: 'build',
      agent: 'ada',
      depends_on: ['scope'],
      rank: 1,
      state: 'Waiting',
    },
  ],
}

describe('plan progress', () => {
  it('is the share of steps that are done', () => {
    expect(flowPercent(flow)).toBe(0)
    expect(flowPercent({ ...flow, tasks: [{ ...flow.tasks[0], state: 'Done' }, flow.tasks[1]] })).toBe(50)
  })

  it('is zero for a plan with no steps', () => {
    expect(planPercent(0, 0)).toBe(0)
  })
})
