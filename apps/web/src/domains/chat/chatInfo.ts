import type { ThreadInfo } from '../../api'

/** A chat as a page names it, and the thread that opens it. Only a chat that nothing names is the main one. */
export type ChatInfo = { title: string; thread?: string }

export function chatInfo(threads: ThreadInfo[] | undefined, id?: string): ChatInfo {
  const thread = threads?.find((thread) => thread.id === id)
  // Until the list has it, the chat still opens by its own id.
  if (!thread) return { title: 'Chat', thread: id }
  // Another chat may have this title too, and the first one is the main chat.
  const isMain = (other: ThreadInfo) => other.title === 'Main' && other.agent_id === thread.agent_id
  return threads?.find(isMain) === thread
    ? { title: 'Main chat', thread: 'main' }
    : { title: thread.title, thread: thread.id }
}
