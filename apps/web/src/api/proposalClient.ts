import { requestJson } from './client'
import type {
  ProposalDecisionResponse,
  ProposalListQuery,
  ProposalListResponse,
  ProposalRecord,
} from './proposalTypes'

function proposalListPath(spaceId: string, query?: ProposalListQuery): string {
  const params = new URLSearchParams()
  if (query?.state) params.set('state', query.state)
  if (query?.thread_id) params.set('thread_id', query.thread_id)
  const qs = params.toString()
  const base = `/api/v1/spaces/${encodeURIComponent(spaceId)}/proposals`
  return qs ? `${base}?${qs}` : base
}

function proposalPath(spaceId: string, proposalId: string, action?: string): string {
  const base = `/api/v1/spaces/${encodeURIComponent(spaceId)}/proposals/${encodeURIComponent(proposalId)}`
  return action ? `${base}/${action}` : base
}

export async function listProposals(
  spaceId: string,
  query?: ProposalListQuery,
): Promise<ProposalListResponse> {
  return requestJson<ProposalListResponse>(proposalListPath(spaceId, query), { method: 'GET' })
}

export async function getProposal(spaceId: string, proposalId: string): Promise<ProposalRecord> {
  return requestJson<ProposalRecord>(proposalPath(spaceId, proposalId), { method: 'GET' })
}

export async function applyProposal(
  spaceId: string,
  proposalId: string,
): Promise<ProposalDecisionResponse> {
  return requestJson<ProposalDecisionResponse>(proposalPath(spaceId, proposalId, 'apply'), {
    method: 'POST',
  })
}

export async function rejectProposal(
  spaceId: string,
  proposalId: string,
): Promise<ProposalDecisionResponse> {
  return requestJson<ProposalDecisionResponse>(proposalPath(spaceId, proposalId, 'reject'), {
    method: 'POST',
  })
}

export async function steerProposal(
  spaceId: string,
  proposalId: string,
  feedback: string,
): Promise<ProposalDecisionResponse> {
  return requestJson<ProposalDecisionResponse>(proposalPath(spaceId, proposalId, 'steer'), {
    method: 'POST',
    body: JSON.stringify({ feedback }),
  })
}
