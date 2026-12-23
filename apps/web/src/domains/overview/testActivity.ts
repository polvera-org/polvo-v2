import type { ActivityResponse, TaskChange, TaskSummary, Turn } from '../../api'
import type { Agent } from '../../shared/model'

/** A Wednesday, where the tests run. */
export const NOW = new Date(2026, 11, 16, 12).getTime()
/** A time in December 2026 where the tests run, as the server writes it. */
export const at = (day: number, hour = 9, minute = 0) => new Date(2026, 11, day, hour, minute).toISOString()

export const agent = (id: string, name: string): Agent => ({
  id,
  name,
  role: '',
  color: '#888',
  status: 'idle',
  model: '',
  soul: '',
})
export const AGENTS = [agent('polvo', 'Polvo'), agent('nina', 'Nina')]

export const turn = (run_id: string, started_at: string, ended_at?: string, more: Partial<Turn> = {}): Turn => ({
  run_id,
  agent_id: 'polvo',
  thread_id: 'main',
  started_at,
  ended_at,
  outcome: ended_at ? 'succeeded' : undefined,
  limit_reached: false,
  handled: false,
  ...more,
})
export const change = (
  task_id: string,
  status: TaskChange['status'],
  at: string,
  more: Partial<TaskChange> = {},
): TaskChange => ({ task_id, title: task_id, status, actor: 'owner', at, ...more })
export const task = (id: string, status: TaskSummary['status'], more: Partial<TaskSummary> = {}): TaskSummary => ({
  id,
  title: id,
  status,
  updated_at: at(16),
  comments: 0,
  ...more,
})
export const activity = (more: Partial<ActivityResponse>): ActivityResponse => ({
  v: 1,
  space_id: 's1',
  counting_since: at(1),
  task_changes: [],
  turns: [],
  ...more,
})
