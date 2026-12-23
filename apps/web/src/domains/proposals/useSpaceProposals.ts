import { useCallback } from 'react'
import { listProposals, useSpaceData, type ProposalRecord } from '../../api'

const CHANGES = ['proposal.created', 'proposal.resolved']
const NONE: ProposalRecord[] = []
const load = async (spaceId: string) => (await listProposals(spaceId)).proposals

export function useSpaceProposals(spaceId: string | null) {
  const [proposals, setProposals, failed] = useSpaceData(spaceId, CHANGES, load)

  const replaceProposal = useCallback(
    (next: ProposalRecord) =>
      setProposals((prev) => prev?.map((item) => (item.id === next.id ? next : item)) ?? null),
    [setProposals],
  )

  return {
    proposals: proposals ?? NONE,
    proposalsLoading: !!spaceId && !proposals && !failed,
    proposalsFailed: !proposals && failed,
    replaceProposal,
  }
}
