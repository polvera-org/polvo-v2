import type { ProposalRecord, ThreadInfo } from '../../api'

export type ProposalGroup = {
  groupId: string
  proposals: ProposalRecord[]
}

export function proposalsForChat(
  proposals: ProposalRecord[],
  agentId: string,
  threadId: string,
): ProposalRecord[] {
  return proposals.filter((proposal) => proposalVisibleInChat(proposal, agentId, threadId))
}

export function proposalVisibleInChat(
  proposal: ProposalRecord,
  agentId: string,
  threadId: string,
): boolean {
  if (proposal.thread_id) return proposal.thread_id === threadId
  return proposal.state === 'pending' && proposal.agent_id === agentId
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

export function replacementForSuperseded(
  proposal: ProposalRecord,
  all: ProposalRecord[],
): ProposalRecord | null {
  if (proposal.state !== 'superseded') return null
  const sameGroup = laterReplacements(proposal, all.filter((item) => item.group_id === proposal.group_id))
  if (sameGroup) return sameGroup
  return laterReplacements(
    proposal,
    all.filter((item) => item.agent_id === proposal.agent_id && sharesPath(proposal, item)),
  )
}

function laterReplacements(proposal: ProposalRecord, candidates: ProposalRecord[]): ProposalRecord | null {
  const later = candidates
    .filter((item) => item.id !== proposal.id && item.state !== 'superseded')
    .filter((item) => item.created_at >= proposal.created_at)
    .sort((a, b) => a.created_at.localeCompare(b.created_at) || a.id.localeCompare(b.id))
  return later.find((item) => item.state === 'pending') ?? later.at(-1) ?? null
}

function sharesPath(a: ProposalRecord, b: ProposalRecord): boolean {
  return a.files.some((file) => b.files.some((other) => other.path === file.path))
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

export function proposalOutcomeLabel(state: ProposalRecord['state']): string {
  if (state === 'applied') return 'Applied'
  if (state === 'rejected') return 'Rejected'
  if (state === 'steered') return 'Steered'
  if (state === 'superseded') return 'Superseded'
  return 'Pending'
}
