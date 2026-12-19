import { useContext } from 'react'
import { LiveBackendContext } from '../chat/LiveBackendProvider'
import { groupProposals, proposalsForChat } from './proposalGroups'
import { ProposalCard } from './ProposalCard'
import './proposals.css'

export function LiveProposalCards({
  agentId,
  threadId,
}: {
  agentId: string
  threadId: string
}) {
  const live = useContext(LiveBackendContext)
  const spaceId = live.space?.id
  if (live.status !== 'authed' || !live.gitSpace || !spaceId) return null
  const visible = proposalsForChat(live.proposals, agentId, threadId)
  if (!visible.length) return null
  const groups = groupProposals(visible)

  async function onApplied() {
    await live.refresh()
    await live.refreshProposals()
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
              all={live.proposals}
              onUpdated={live.replaceProposal}
              onApplied={() => void onApplied()}
            />
          ))}
        </section>
      ))}
    </div>
  )
}

export function useVisibleProposalCount(agentId: string, threadId: string): number {
  const live = useContext(LiveBackendContext)
  if (live.status !== 'authed' || !live.gitSpace) return 0
  return proposalsForChat(live.proposals, agentId, threadId).length
}
