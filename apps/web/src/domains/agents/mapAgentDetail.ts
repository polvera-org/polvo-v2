import { isSilhouetteShape } from '../../character/silhouette'
import { colors, type Agent } from '../../shared/model'
import type { AgentDetail, AgentInfo } from '../../api'
import { skillFolderId, skillUiId } from '../skills/skill'

export function mapAgentDetail(detail: AgentDetail): Agent {
  return {
    id: detail.id,
    name: detail.name,
    role: detail.role || 'Specialist',
    color: detail.color || colors[0],
    shape: isSilhouetteShape(detail.shape) ? detail.shape : undefined,
    avatar: detail.avatar,
    model: detail.model,
    useDefault: detail.use_default_model,
    skills: (detail.skills ?? []).map(skillUiId),
    projects: detail.projects ?? [],
    credentials: detail.credential_aliases ?? [],
    soul: detail.soul ?? '',
    profileId: detail.profile_id,
    account: detail.account_alias,
    harness: detail.harness ?? 'crab',
    fallbacks: (detail.fallbacks ?? []).map((item) => ({
      model: item.model,
      account: item.account_alias,
      harness: item.harness,
    })),
    status: 'idle',
  }
}

export function mapListedAgent(info: AgentInfo, index: number): Agent {
  return {
    id: info.id,
    name: info.name,
    role: index === 0 ? 'Orchestrator' : 'Specialist',
    color: colors[index % colors.length],
    status: 'idle',
    model: '',
    useDefault: true,
    soul: '',
    skills: [],
    credentials: [],
  }
}

export function sortMainFirst(agents: Agent[], mainId: string): Agent[] {
  const main = agents.find((a) => a.id === mainId) ?? agents[0]
  if (!main) return agents
  return [main, ...agents.filter((a) => a.id !== main.id)]
}

export function agentPatchFromDraft(agent: Agent): Record<string, unknown> {
  return {
    name: agent.name,
    role: agent.role,
    color: agent.color,
    shape: agent.shape ?? null,
    avatar: agent.avatar ?? null,
    model: agent.model,
    use_default_model: agent.useDefault ?? false,
    account_alias: agent.account ?? null,
    harness: agent.harness ?? 'crab',
    fallbacks: (agent.fallbacks ?? []).map((item) => ({
      model: item.model,
      account_alias: item.account ?? null,
      harness: item.harness ?? 'crab',
    })),
    skills: (agent.skills ?? []).map(skillFolderId),
    projects: agent.projects ?? [],
    credential_aliases: agent.credentials ?? [],
    soul: agent.soul,
  }
}
