import type { AgentInfo, SpaceDetailResponse, SpaceInfo } from '../api'
import { mapAgentDetail, mapListedAgent, sortMainFirst } from '../domains/agents/mapAgentDetail'
import type { Agent } from '../shared/model'

export function rosterFromDetail(detail: SpaceDetailResponse): Agent[] {
  return sortMainFirst(detail.agents.map(mapAgentDetail), detail.main_agent_id)
}

export function rosterFromListed(space: SpaceInfo): Agent[] {
  return space.agents.map((info: AgentInfo, index: number) => mapListedAgent(info, index))
}

export function soulDocsFromAgents(agents: Agent[]): import('../shared/model').Doc[] {
  return agents.map((a) => ({
    path: `agents/${a.id}/SOUL.md`,
    text: a.soul,
    loaded: true,
  }))
}
