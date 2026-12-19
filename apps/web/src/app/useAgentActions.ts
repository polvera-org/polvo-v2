import { useCallback } from 'react'
import {
  createAgent,
  deleteAgentApi,
  updateAgent,
  updateSpace,
} from '../api'
import type { AgentMembershipGroup } from '../api'
import { agentPatchFromDraft } from '../domains/agents/mapAgentDetail'
import { colors, type Agent } from '../shared/model'
import type { Membership, Space } from '../shared/agentSpaces'

export function useAgentActions({
  spaceId,
  agents,
  spaces,
  current,
  memberships: groups,
  refresh,
}: {
  spaceId: string
  agents: Agent[]
  spaces: Space[]
  current: string
  memberships?: AgentMembershipGroup[]
  refresh: () => Promise<void>
}) {
  const mainId = agents[0]?.id ?? ''

  const memberships = useCallback(
    (agent: Agent): Membership[] => {
      const group = groups?.find((item) => item.agent_id === agent.id)
      if (group) {
        return group.spaces.map((space) => ({
          id: space.space_id,
          name: space.name,
          assigned: space.assigned,
          main: space.main,
        }))
      }
      return spaces.map((space) => ({
        ...space,
        assigned: space.id === current,
        main: space.id === current && agent.id === mainId,
      }))
    },
    [current, groups, mainId, spaces],
  )

  const update = useCallback(
    async (agent: Agent, access?: string[]) => {
      if (!spaceId) return
      await updateAgent(spaceId, agent.id, {
        ...agentPatchFromDraft(agent),
        ...(access ? { space_ids: access } : {}),
      })
      await refresh()
    },
    [refresh, spaceId],
  )

  const makeMain = useCallback(
    async (id: string) => {
      if (!spaceId) return
      await updateSpace(spaceId, { main_agent_id: id })
      await refresh()
    },
    [refresh, spaceId],
  )

  const addAgent = useCallback(
    async (agent: Agent) => {
      if (!spaceId) return
      const created = await createAgent(spaceId, {
        name: agent.name,
        role: agent.role || 'Specialist',
        color: agent.color || colors[agents.length % colors.length],
        model: agent.useDefault ? undefined : agent.model,
        soul: agent.soul,
      })
      await refresh()
      return created.id
    },
    [agents.length, refresh, spaceId],
  )

  const removeAgent = useCallback(
    async (id: string) => {
      if (!spaceId || id === mainId) return
      await deleteAgentApi(spaceId, id)
      await refresh()
    },
    [mainId, refresh, spaceId],
  )

  return { mainId, memberships, update, makeMain, addAgent, removeAgent }
}
