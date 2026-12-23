import { describe, expect, it } from 'vitest'
import { readFlow, type Flow } from './flow'

const flowOf = (result: Flow | { error: string }): Flow => {
  if ('error' in result) throw new Error(result.error)
  return result
}

describe('readFlow', () => {
  it('fills the defaults for id and title only', () => {
    const flow = flowOf(
      readFlow(
        `steps:
  - id: design
    title: Write the design
`,
        'Plan',
      ),
    )
    expect(flow).toEqual({
      title: 'Plan',
      tasks: [
        {
          id: 'design',
          title: 'Write the design',
          phase: 'build',
          agent: '',
          depends_on: [],
          rank: 0,
          state: 'Waiting',
        },
      ],
    })
  })

  it('reads each status into the task state', () => {
    const flow = flowOf(
      readFlow(
        `steps:
  - id: a
    title: Todo
    status: todo
  - id: b
    title: Doing
    status: doing
  - id: c
    title: Done
    status: done
  - id: d
    title: Other
    status: anything
`,
        'Plan',
      ),
    )
    expect(flow.tasks.map((task) => [task.id, task.state])).toEqual([
      ['a', 'Waiting'],
      ['b', 'Running'],
      ['c', 'Done'],
      ['d', 'Waiting'],
    ])
  })

  it('accepts an old file with version: 1 and no status', () => {
    const flow = flowOf(
      readFlow(
        `version: 1
steps:
  - id: scope
    title: Scope
    phase: plan
    agent: polvo
    depends_on: []
  - id: build
    title: Build
    phase: build
    agent: ada
    depends_on: [scope]
`,
        'Plan',
      ),
    )
    expect(flow.tasks).toMatchObject([
      { id: 'scope', phase: 'plan', agent: 'polvo', depends_on: [], rank: 0, state: 'Waiting' },
      { id: 'build', phase: 'build', agent: 'ada', depends_on: ['scope'], rank: 1, state: 'Waiting' },
    ])
  })

  it('gives an error for an unknown dependency', () => {
    const result = readFlow(
      `steps:
  - id: build
    title: Build
    depends_on: [missing]
`,
      'Plan',
    )
    expect(result).toEqual({ error: 'Missing or circular dependencies: build' })
  })

  it('gives an error for a cycle', () => {
    const result = readFlow(
      `steps:
  - id: a
    title: A
    depends_on: [b]
  - id: b
    title: B
    depends_on: [a]
`,
      'Plan',
    )
    expect(result).toEqual({ error: 'Missing or circular dependencies: a, b' })
  })

  it('gives an error for duplicate ids', () => {
    const result = readFlow(
      `steps:
  - id: a
    title: A
  - id: a
    title: Again
`,
      'Plan',
    )
    expect(result).toEqual({ error: 'Duplicate step: a' })
  })

  it('gives an error for an unknown phase', () => {
    const result = readFlow(
      `steps:
  - id: a
    title: A
    phase: test
`,
      'Plan',
    )
    expect(result).toEqual({
      error: 'Check each step’s id, title, agent, phase and depends_on list.',
    })
  })
})
