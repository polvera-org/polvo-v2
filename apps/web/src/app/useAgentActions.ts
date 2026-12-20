import { createAgent, deleteAgentApi, updateAgent, updateSpace, type AgentMembershipGroup } from '../api'
import { agentPatchFromDraft } from '../domains/agents/mapAgentDetail'
import { colors, type Agent, type Membership, type Space } from '../shared/model'

/** Changes to the agents of one space. Each one reloads the space when the server has saved it. */
export function useAgentActions({
  spaceId,
  agents,
  spaces,
  memberships: groups,
  refresh,
}: {
  spaceId: string
  agents: Agent[]
  spaces: Space[]
  memberships?: AgentMembershipGroup[]
  refresh: () => Promise<void>
}) {
  const mainId = agents[0]?.id ?? ''

  function memberships(agent: Agent): Membership[] {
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
      assigned: space.id === spaceId,
      main: space.id === spaceId && agent.id === mainId,
    }))
  }

  async function update(agent: Agent, access?: string[]) {
    await updateAgent(spaceId, agent.id, {
      ...agentPatchFromDraft(agent),
      ...(access ? { space_ids: access } : {}),
    })
    await refresh()
  }

  async function makeMain(id: string) {
    await updateSpace(spaceId, { main_agent_id: id })
    await refresh()
  }

  async function addAgent(name: string) {
    const created = await createAgent(spaceId, {
      name,
      role: 'Specialist',
      color: colors[agents.length % colors.length],
      soul: '',
    })
    await refresh()
    return created.id
  }

  async function removeAgent(id: string) {
    if (id === mainId) return
    await deleteAgentApi(spaceId, id)
    await refresh()
  }

  return { memberships, update, makeMain, addAgent, removeAgent }
}
