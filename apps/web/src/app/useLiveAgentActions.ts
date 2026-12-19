import { useCallback } from 'react'
import {
  createAgent,
  deleteAgentApi,
  updateAgent,
  updateSpace,
} from '../api'
import { agentPatchFromDraft } from '../domains/agents/mapAgentDetail'
import { colors, type Agent } from '../shared/model'
import type { Membership, Space } from '../shared/agentSpaces'

export function useLiveAgentActions({
  spaceId,
  agents,
  spaces,
  current,
  refresh,
}: {
  spaceId: string
  agents: Agent[]
  spaces: Space[]
  current: string
  refresh: () => Promise<void>
}) {
  const mainId = agents[0]?.id ?? ''

  const memberships = useCallback(
    (agent: Agent): Membership[] =>
      spaces.map((space) => ({
        ...space,
        assigned: space.id === current,
        main: space.id === current && agent.id === mainId,
      })),
    [current, mainId, spaces],
  )

  const update = useCallback(
    async (agent: Agent) => {
      if (!spaceId) return
      await updateAgent(spaceId, agent.id, agentPatchFromDraft(agent))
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
