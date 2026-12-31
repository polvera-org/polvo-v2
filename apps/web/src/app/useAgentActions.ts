import {
  createAgent,
  deleteAgentApi,
  getSpaceDetail,
  updateAgent,
  updateSpace,
  type AgentMembershipGroup,
} from '../api'
import { agentPatchFromDraft } from '../domains/agents/mapAgentDetail'
import { accessWith, type Tick } from '../domains/settings/unsavedEdits'
import { colors, type Agent, type Membership, type Space } from '../shared/model'

/** Changes to the agents of one space. Each one reloads the space when the server has saved it. */
export function useAgentActions({
  spaceId,
  agents,
  spaces,
  loaded,
  memberships: groups,
  refresh,
}: {
  spaceId: string
  agents: Agent[]
  spaces: Space[]
  /** False when only the names of the agents are known, not their settings. */
  loaded: boolean
  memberships?: AgentMembershipGroup[]
  refresh: () => Promise<void>
}) {
  const mainId = agents[0]?.id ?? ''

  function memberships(agent: Agent, known = groups): Membership[] {
    const group = known?.find((item) => item.agent_id === agent.id)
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

  async function update(agent: Agent, ticks: Tick[] = []) {
    // The change holds every setting, so it would empty the ones that are not known.
    if (!loaded) throw new Error('The settings of this agent did not load. Reload the page, then try again.')
    // The server takes the agent out of every space that is not in `space_ids`, and closes its chats there. A share
    // from another space sends no event here, so the ticks go on the spaces that the server has now.
    const access = ticks.some((tick) => tick.grant === 'spaces')
      ? accessWith(memberships(agent, (await getSpaceDetail(spaceId)).memberships), ticks)
      : undefined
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
    // Also after a refusal: it names a chat that an event may just have made.
    await deleteAgentApi(spaceId, id).finally(refresh)
  }

  return { memberships, update, makeMain, addAgent, removeAgent }
}
