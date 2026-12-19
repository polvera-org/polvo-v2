import type { Agent } from '../../shared/model'
import type { OverviewAgentActivity, SpaceUsageSummaryResponse } from '../../api'

export function applyLiveActivity(agents: Agent[], usage: SpaceUsageSummaryResponse | null): Agent[] {
  if (!usage) return agents
  const active = new Set((usage.active_agents ?? []).map((item) => item.agent_id))
  const waiting = new Set((usage.waiting_agents ?? []).map((item) => item.agent_id))
  return agents.map((agent) => ({
    ...agent,
    status: active.has(agent.id) ? 'working' : waiting.has(agent.id) ? 'attention' : 'idle',
  }))
}

export function activityForAgent(
  usage: SpaceUsageSummaryResponse | null,
  agentId: string,
): OverviewAgentActivity | undefined {
  return (
    usage?.active_agents?.find((item) => item.agent_id === agentId) ??
    usage?.waiting_agents?.find((item) => item.agent_id === agentId)
  )
}
