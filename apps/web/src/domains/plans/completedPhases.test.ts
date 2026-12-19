import { describe, expect, it } from 'vitest'
import { completedPhases } from './completedPhases'
import type { Task } from './flow'

const task = (id: string, phase: Task['phase'], state: Task['state']): Task => ({
  id,
  title: id,
  phase,
  agent: 'polvo',
  depends_on: [],
  rank: 0,
  state,
})

describe('completed plan phases', () => {
  it('returns only phases whose steps are all done', () => {
    expect(
      completedPhases([
        task('scope', 'plan', 'Done'),
        task('build', 'build', 'Running'),
        task('review', 'review', 'Done'),
      ]),
    ).toEqual(['plan', 'review'])
  })
})
