import type { ProposalRecord, ThreadInfo } from '../../api'

export type ProposalGroup = {
  groupId: string
  proposals: ProposalRecord[]
}

/**
 * The proposals that a chat shows: the ones that wait for the owner, and the ones in `decided`.
 * One that names no chat is shown in every chat of its agent.
 */
export function proposalsForChat(
  proposals: ProposalRecord[],
  agentId: string,
  threadId: string,
  decided: string[] = [],
): ProposalRecord[] {
  return proposals.filter(
    (proposal) =>
      (proposal.state === 'pending' || decided.includes(proposal.id)) &&
      (proposal.thread_id ? proposal.thread_id === threadId : proposal.agent_id === agentId),
  )
}

export function groupProposals(proposals: ProposalRecord[]): ProposalGroup[] {
  const order: string[] = []
  const buckets = new Map<string, ProposalRecord[]>()
  for (const proposal of proposals) {
    const existing = buckets.get(proposal.group_id)
    if (existing) {
      existing.push(proposal)
      continue
    }
    buckets.set(proposal.group_id, [proposal])
    order.push(proposal.group_id)
  }
  return order.map((groupId) => ({ groupId, proposals: buckets.get(groupId) ?? [] }))
}

export function defaultThreadId(threads: ThreadInfo[], agentId: string): string | null {
  return threads.find((thread) => thread.agent_id === agentId)?.id ?? null
}

export function chatHasPendingProposal(
  chat: { agent: string; thread: string },
  pending: ProposalRecord[],
  threads: ThreadInfo[],
): boolean {
  const fallback = defaultThreadId(threads, chat.agent)
  return pending.some((proposal) => {
    if (proposal.state !== 'pending' || proposal.agent_id !== chat.agent) return false
    if (!proposal.thread_id) return chat.thread === 'main' || chat.thread === fallback
    if (proposal.thread_id === chat.thread) return true
    return chat.thread === 'main' && proposal.thread_id === fallback
  })
}
