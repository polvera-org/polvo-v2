import { describe, expect, it } from 'vitest'
import type { ProposalRecord, TaskSummary } from '../../api'
import { needsOwner } from './needs'
import { activity, AGENTS, at, change, NOW, task, turn } from './testActivity'

const needs = (tasks: TaskSummary[], more: Parameters<typeof activity>[0], proposals: ProposalRecord[] = []) =>
  needsOwner({ activity: activity(more), tasks, proposals, agents: AGENTS }, NOW)

describe('stopped chats', () => {
  it('shows a chat only while its last turn did not finish', () => {
    const failed = turn('r1', at(15), at(15, 10), { outcome: 'failed', error_message: 'It  broke' })
    expect(needs([], { turns: [failed] })).toMatchObject([{ kind: 'stopped', thread: 'main', why: 'It broke' }])
    expect(needs([], { turns: [failed, turn('r2', at(15, 11))] })).toEqual([])
    expect(needs([], { turns: [failed, turn('r2', at(15, 11), at(15, 12))] })).toEqual([])
    expect(needs([], { turns: [turn('r3', at(15), at(15, 10), { outcome: 'cancelled' })] })).toEqual([])
  })

  it('hides a stop that is handled, and shows the next stop of that chat', () => {
    const handled = turn('r1', at(15), at(15, 10), { outcome: 'failed', handled: true })
    expect(needs([], { turns: [handled] })).toEqual([])
    const again = turn('r2', at(15, 11), at(15, 12), { outcome: 'failed' })
    expect(needs([], { turns: [handled, again] })).toMatchObject([{ kind: 'stopped', key: 'r2' }])
  })

  it('says why, and shortens a long error', () => {
    const why = (more: object) => needs([], { turns: [turn('r1', at(15), at(15, 10), more)] })[0]
    expect(why({ outcome: 'interrupted' })).toMatchObject({
      why: 'Polvo restarted while Polvo was working. Reply to carry on.',
    })
    expect(why({ outcome: 'sandbox_lost' })).toMatchObject({ why: 'It could not use its sandbox. Check that Docker is running, then reply.' })
    expect(why({ outcome: 'failed', limit_reached: true, error_message: '429' })).toMatchObject({
      why: 'Limit reached. Reply to carry on.',
    })
    const long = why({ outcome: 'failed', error_message: 'x'.repeat(300) })
    expect(long.kind === 'stopped' && long.why).toHaveLength(120)
  })
})

it('shows one row for the proposals that belong together, and only while they wait', () => {
  const proposal = (id: string, state: string, path: string) =>
    ({ id, group_id: 'g', state, agent_id: 'nina', created_at: at(16), files: [{ path }] }) as unknown as ProposalRecord
  const waiting = [proposal('a', 'pending', 'agents/nina/SOUL.md'), proposal('b', 'pending', 'agents/polvo/SOUL.md')]
  expect(needs([], {}, waiting)).toMatchObject([{ kind: 'proposal', agent: 'nina', what: 'its instructions' }])
  expect(needs([], {}, [proposal('a', 'approved', 'agents/nina/SOUL.md')])).toEqual([])
})

describe('tasks in doing', () => {
  const chats = [{ thread_id: 'main', agent_id: 'polvo', title: 'Main', at: at(10) }]
  const doing = task('menu', 'doing', { chats })
  const entered = [change('menu', 'doing', at(10))]

  it('is stuck from 3 days after it was taken up, when no chat worked on it', () => {
    const since = (day: number, hour = 9) => needs([task('menu', 'doing')], { task_changes: [change('menu', 'doing', at(day, hour))] })
    expect(since(13, 13)).toEqual([])
    expect(since(13, 11)).toMatchObject([
      { state: 'in doing for 3 days', why: 'Nobody has worked on it since Sunday.' },
    ])
  })

  it('is not stuck when one of its chats worked in the last 3 days or works now', () => {
    expect(needs([doing], { task_changes: entered, turns: [turn('r1', at(15), at(15, 10))] })).toEqual([])
    expect(needs([doing], { task_changes: entered, turns: [turn('r1', at(10))] })).toEqual([])
  })

  it('counts from the end of the last turn of its chats, and says so', () => {
    const turns = [turn('r1', at(10), at(10, 10)), turn('r2', at(12), at(12, 10))]
    expect(needs([doing], { task_changes: entered, turns })).toMatchObject([
      {
        at: Date.parse(at(12, 10)),
        state: 'in doing, no work on it for 4 days',
        why: 'Polvo last worked on it on Saturday.',
      },
    ])
    const failed = turn('r2', at(12), at(12, 10), { outcome: 'failed' })
    expect(needs([doing], { task_changes: entered, turns: [failed] }).find(({ kind }) => kind === 'task')).toMatchObject({
      state: 'in doing, no work on it for 4 days',
      why: 'Polvo’s last turn on it did not finish.',
    })
  })

  it('takes the latest of several chats, and leaves out turns from before it was taken up', () => {
    const two = task('menu', 'doing', { chats: [...chats, { ...chats[0], thread_id: 'other' }] })
    const old = turn('r1', at(12), at(12, 10))
    const recent = turn('r2', at(15), at(15, 10), { thread_id: 'other' })
    expect(needs([two], { task_changes: entered, turns: [old, recent] })).toEqual([])
    expect(
      needs([doing], { task_changes: entered, turns: [turn('r0', at(8), at(8, 10))] }),
    ).toMatchObject([{ state: 'in doing for 6 days', why: 'Nobody has worked on it since Thursday.' }])
  })

  it('claims nothing about chats from before the turns that are known', () => {
    const task_changes = [change('menu', 'doing', new Date(2026, 10, 20).toISOString())]
    expect(needs([doing], { task_changes })).toMatchObject([
      { state: 'in doing for 26 days', why: 'No chat has worked on it in the last 14 days.' },
    ])
  })
})

it('shows a task that was given to an agent and not started for 3 days', () => {
  const given = (assignee: string, day: number) => needs([task('menu', 'todo', { assignee, updated_at: at(day) })], {})
  expect(given('nina', 13)).toMatchObject([{ state: 'assigned to Nina, not started for 3 days' }])
  expect(given('nina', 14)).toEqual([])
  expect(given('owner', 1)).toEqual([])
})

it('puts the newest first', () => {
  const turns = [turn('r1', at(15), at(15, 10), { outcome: 'failed' })]
  const kinds = needs([task('menu', 'todo', { assignee: 'nina', updated_at: at(10) })], { turns }).map((n) => n.kind)
  expect(kinds).toEqual(['stopped', 'task'])
})
