import { useCallback } from 'react'
import { getSpaceDetail, listWorkflowRuns } from '../../../api'
import { useFollowed } from '../useEventRules'
import type { Answer } from './steps'

const CHANGES = ['workflows.changed', 'agents.changed', 'extensions.changed']

/** An agent can have many chats, and an answer that is waited for is in one of the last. */
const CHATS = 10

/** The runs in the last chats of these agents since `since`: they say what became of a message. Nothing until they loaded. */
export function useAnswers(spaceId: string, agentIds: string[], since: string | undefined): Answer[] | undefined {
  const who = [...new Set(agentIds)].sort().join('/')
  const get = useCallback(async () => {
    if (!since) return []
    const { threads } = await getSpaceDetail(spaceId)
    const chats = threads
      .filter((chat) => who.split('/').includes(chat.agent_id) && Date.parse(chat.updated_at) >= Date.parse(since))
      .sort((a, b) => Date.parse(b.updated_at) - Date.parse(a.updated_at))
      .slice(0, CHATS)
    const runs = await Promise.all(chats.map((chat) => listWorkflowRuns(spaceId, chat.id)))
    return chats.flatMap((chat, at) => runs[at].map((run) => ({ run, agentId: chat.agent_id, threadId: chat.id })))
  }, [spaceId, who, since])
  return useFollowed(spaceId, 'answers', get, CHANGES).saved
}
