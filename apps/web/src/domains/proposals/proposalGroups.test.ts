import { describe, expect, it } from 'vitest'
import type { ProposalRecord, ThreadInfo } from '../../api'
import {
  chatHasPendingProposal,
  groupProposals,
  proposalsForChat,
} from './proposalGroups'
import { proposalFileApiRef } from './proposalPaths'

function proposal(partial: Partial<ProposalRecord> & Pick<ProposalRecord, 'id'>): ProposalRecord {
  return {
    space_id: 'spc_1',
    agent_id: 'polvo',
    group_id: 'grp_a',
    state: 'pending',
    reason: 'Tighten voice',
    requested_access: [],
    files: [{ path: 'agents/polvo/SOUL.md', base_revision: 'abc', proposed_text: 'x', diff_text: '' }],
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    ...partial,
  }
}

const threads: ThreadInfo[] = [
  {
    id: 'thr_main',
    space_id: 'spc_1',
    agent_id: 'polvo',
    title: 'Main',
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
  },
  {
    id: 'thr_other',
    space_id: 'spc_1',
    agent_id: 'polvo',
    title: 'Other',
    created_at: '2026-01-02T00:00:00Z',
    updated_at: '2026-01-02T00:00:00Z',
  },
]

describe('proposal chat visibility and grouping', () => {
  it('shows what waits in the chat and what was just decided, never an older decision', () => {
    const rows = [
      proposal({ id: 'p1', thread_id: 'thr_main' }),
      proposal({ id: 'p2', thread_id: 'thr_other' }),
      proposal({ id: 'p3', agent_id: 'polvo' }),
      proposal({ id: 'p4', agent_id: 'ada' }),
      proposal({ id: 'p5', thread_id: 'thr_main', state: 'applied' }),
      proposal({ id: 'p6', thread_id: 'thr_main', state: 'rejected' }),
      proposal({ id: 'p7', state: 'steered' }),
    ]
    const shown = (decided?: string[]) => proposalsForChat(rows, 'polvo', 'thr_main', decided).map((row) => row.id)
    expect(shown()).toEqual(['p1', 'p3'])
    expect(shown(['p2', 'p6', 'p7'])).toEqual(['p1', 'p3', 'p6', 'p7'])
  })

  it('groups related proposals by group_id in first-seen order', () => {
    const grouped = groupProposals([
      proposal({ id: 'p1', group_id: 'grp_b' }),
      proposal({ id: 'p2', group_id: 'grp_a' }),
      proposal({ id: 'p3', group_id: 'grp_b' }),
    ])
    expect(grouped.map((group) => group.groupId)).toEqual(['grp_b', 'grp_a'])
    expect(grouped[0].proposals.map((row) => row.id)).toEqual(['p1', 'p3'])
  })

  it('marks the originating roster thread, including main aliases', () => {
    const pending = [proposal({ id: 'p1', thread_id: 'thr_main' })]
    expect(chatHasPendingProposal({ agent: 'polvo', thread: 'main' }, pending, threads)).toBe(true)
    expect(chatHasPendingProposal({ agent: 'polvo', thread: 'thr_other' }, pending, threads)).toBe(
      false,
    )
    const unthreaded = [proposal({ id: 'p2' })]
    expect(chatHasPendingProposal({ agent: 'polvo', thread: 'main' }, unthreaded, threads)).toBe(true)
  })

  it('maps proposal file paths onto API roots', () => {
    expect(proposalFileApiRef('agents/polvo/SOUL.md', 'polvo')).toEqual({
      root: 'agents',
      path: 'polvo/SOUL.md',
    })
    expect(proposalFileApiRef('SOUL.md', 'polvo')).toEqual({ root: 'agents', path: 'polvo/SOUL.md' })
    expect(proposalFileApiRef('../SOUL.md', 'polvo')).toBeNull()
  })
})
