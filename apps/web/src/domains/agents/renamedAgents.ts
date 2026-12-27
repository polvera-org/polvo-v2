import type { SpaceDetailResponse } from '../../api'
import { portableAgentId } from '../chat/chatsFromThreads'

/** The id of an agent follows its name. */
export type Rename = { from: string; to: string }

type Team = Pick<SpaceDetailResponse, 'id' | 'agents' | 'threads'>

/**
 * The agents that got another id between two answers of the server, from this page or another one. The chats of an
 * agent stay its own, so they say who it is now. One without chats is the one that came when it went.
 */
export function renamedAgents(before: Team, after: Team): Rename[] {
  const missing = (from: Team, to: Team) =>
    from.agents.map((agent) => agent.id).filter((id) => !to.agents.some((agent) => agent.id === id))
  const gone = missing(before, after)
  const came = missing(after, before)
  const chatsOf = (team: Team, id: string) =>
    team.threads.filter((thread) => portableAgentId(team.id, thread.agent_id) === id).map((thread) => thread.id)
  return gone.flatMap((from) => {
    const chats = chatsOf(before, from)
    const same = came.find((id) => chatsOf(after, id).some((chat) => chats.includes(chat)))
    // A deleted agent keeps its chats.
    const only = gone.length === 1 && came.length === 1 && !chatsOf(after, from).length ? came[0] : undefined
    const to = same ?? only
    return to ? [{ from, to }] : []
  })
}
