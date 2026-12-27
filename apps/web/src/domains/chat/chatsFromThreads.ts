import type { ThreadInfo } from '../../api'
import type { Chat, Agent } from '../../shared/model'

export function portableAgentId(spaceId: string, agentId: string) {
  const prefix = `${spaceId}:`
  return agentId.startsWith(prefix) ? agentId.slice(prefix.length) : agentId
}

export function chatsFromThreads(
  spaceId: string,
  threads: ThreadInfo[],
  agents: Agent[],
): Chat[] {
  const rows: Chat[] = threads.map((thread) => {
    const agent = portableAgentId(spaceId, thread.agent_id)
    const main = thread.title === 'Main'
    return {
      agent,
      thread: main ? 'main' : thread.id,
      title: main ? 'Main chat' : thread.title,
      updated: Date.parse(thread.updated_at) || 0,
      delegated: thread.delegated,
    }
  })
  for (const agent of agents) {
    if (!rows.some((chat) => chat.agent === agent.id && chat.thread === 'main')) {
      rows.unshift({ agent: agent.id, thread: 'main', title: 'Main chat', updated: 0 })
    }
  }
  // The main chat comes first, the others newest first.
  return rows.sort((a, b) => Number(b.thread === 'main') - Number(a.thread === 'main') || b.updated - a.updated)
}

/** The chats that the sidebar lists under an agent: the owner's own, not the ones a teammate started. */
export function ownChats(chats: Chat[], agentId: string): Chat[] {
  return chats.filter((chat) => chat.agent === agentId && !chat.delegated)
}
