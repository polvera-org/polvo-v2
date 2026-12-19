import type { ThreadInfo } from '../../api'
import type { Chat } from '../../shared/chats'
import type { Agent } from '../../shared/model'

function portableAgentId(spaceId: string, agentId: string) {
  const prefix = `${spaceId}:`
  return agentId.startsWith(prefix) ? agentId.slice(prefix.length) : agentId
}

export function liveChatsFromThreads(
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
    }
  })
  for (const agent of agents) {
    if (!rows.some((chat) => chat.agent === agent.id && chat.thread === 'main')) {
      rows.unshift({ agent: agent.id, thread: 'main', title: 'Main chat', updated: 0 })
    }
  }
  return rows.sort((a, b) => b.updated - a.updated)
}
