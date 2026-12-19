export type ProposalState = 'pending' | 'applied' | 'rejected' | 'steered' | 'superseded'

export interface ProposalFileRecord {
  path: string
  base_revision: string
  proposed_text: string
  diff_text: string
}

export interface ProposalRecord {
  id: string
  space_id: string
  agent_id: string
  thread_id?: string
  run_id?: string
  group_id: string
  state: ProposalState
  reason: string
  steer_feedback?: string
  requested_access: string[]
  files: ProposalFileRecord[]
  created_at: string
  updated_at: string
  resolved_at?: string
}

export interface ProposalListResponse {
  v: number
  space_id: string
  proposals: ProposalRecord[]
}

export interface ProposalDecisionResponse {
  v: number
  proposal: ProposalRecord
  applied: boolean
  idempotent: boolean
}

export interface SteerProposalRequest {
  feedback: string
}

export interface ProposalListQuery {
  state?: ProposalState
  thread_id?: string
}
