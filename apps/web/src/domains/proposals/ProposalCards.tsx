import { useContext, useState } from 'react'
import type { ProposalRecord } from '../../api'
import { BackendContext } from '../backend/BackendProvider'
import { groupProposals, proposalsForChat } from './proposalGroups'
import { ProposalCard } from './ProposalCard'
import './proposals.css'

/** How long a card says what was decided before it leaves. */
const DECIDED_MS = 5000

/** The proposals that wait for the owner in a chat. One that he decides says so for a moment, then leaves. */
export function ProposalCards({
  agentId,
  threadId,
}: {
  agentId: string
  threadId: string
}) {
  const live = useContext(BackendContext)
  const [decided, setDecided] = useState<string[]>([])
  const spaceId = live.space?.id
  if (live.status !== 'authed' || !live.gitSpace || !spaceId) return null
  const visible = proposalsForChat(live.proposals, agentId, threadId, decided)
  if (!visible.length) return null
  const groups = groupProposals(visible)
  const update = (next: ProposalRecord) => {
    live.replaceProposal(next)
    if (next.state === 'pending') return
    setDecided((ids) => [...ids, next.id])
    setTimeout(() => setDecided((ids) => ids.filter((id) => id !== next.id)), DECIDED_MS)
  }

  return (
    <div className="pv-proposal-stack" aria-label="Identity proposals">
      {groups.map((group) => (
        <section className="pv-proposal-group" key={group.groupId}>
          {group.proposals.length > 1 && (
            <div className="pv-proposal-group-label">Related changes</div>
          )}
          {group.proposals.map((proposal) => (
            <ProposalCard
              key={proposal.id}
              spaceId={spaceId}
              proposal={proposal}
              onUpdated={update}
              onApplied={() => void live.refresh()}
            />
          ))}
        </section>
      ))}
    </div>
  )
}

export function useVisibleProposalCount(agentId: string, threadId: string): number {
  const live = useContext(BackendContext)
  if (live.status !== 'authed' || !live.gitSpace) return 0
  return proposalsForChat(live.proposals, agentId, threadId).length
}
