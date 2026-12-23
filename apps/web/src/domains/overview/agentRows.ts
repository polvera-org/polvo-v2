import type { ActivityResponse, SpaceUsageSummaryResponse, TaskSummary } from '../../api'
import type { Agent } from '../../shared/model'
import { assignedAgent } from '../tasks/TaskAssignee'

export type AgentRow = {
  agent: Agent
  /** The open tasks that it should do. */
  assigned: number
  /** The chat to open. */
  thread?: string
} & (
  | { state: 'working'; since?: number; now: string }
  | { state: 'waiting'; plan: string }
  | { state: 'free'; next?: string }
)

/** What each agent does now and what waits for it: who works first, then who has most to do. */
export function agentRows(
  agents: Agent[],
  usage: SpaceUsageSummaryResponse,
  tasks: TaskSummary[],
  activity: ActivityResponse | null,
): AgentRow[] {
  const order = { working: 0, waiting: 1, free: 2 }
  return agents
    .map((agent): AgentRow => {
      const mine = tasks.filter(({ status, assignee }) => status !== 'done' && assignedAgent(agents, assignee) === agent)
      const row = { agent, assigned: mine.length }
      const active = usage.active_agents.find(({ agent_id }) => agent_id === agent.id)
      if (active) {
        const linked = activity?.task_changes.filter(({ run_id }) => run_id === active.run_id).at(-1)
        const title = linked && (tasks.find(({ id }) => id === linked.task_id)?.title ?? linked.title)
        const since = active.started_at ? Date.parse(active.started_at) : undefined
        return { ...row, state: 'working', since, now: title ?? active.task, thread: active.thread_id }
      }
      const waiting = usage.waiting_agents.find(({ agent_id }) => agent_id === agent.id)
      if (waiting) return { ...row, state: 'waiting', plan: waiting.task, thread: waiting.thread_id || undefined }
      // The list is in the order of priority.
      return { ...row, state: 'free', next: mine.find(({ status }) => status === 'todo')?.title }
    })
    .sort((a, b) => order[a.state] - order[b.state] || b.assigned - a.assigned)
}
