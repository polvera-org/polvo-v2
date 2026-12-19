import { useState } from 'react'
import {
  applyProposal,
  mapUnknownError,
  PolvoApiError,
  rejectProposal,
  steerProposal,
  type ProposalRecord,
} from '../../api'

export type ProposalConflict = {
  message: string
  repair?: string
}

export function useProposalDecision({
  spaceId,
  proposal,
  onUpdated,
  onApplied,
}: {
  spaceId: string
  proposal: ProposalRecord
  onUpdated: (next: ProposalRecord) => void
  onApplied: () => void
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [conflict, setConflict] = useState<ProposalConflict | null>(null)
  const [steerOpen, setSteerOpen] = useState(false)
  const [feedback, setFeedback] = useState('')

  async function run(action: () => Promise<ProposalRecord>, applied = false) {
    setBusy(true)
    setError(null)
    try {
      const next = await action()
      setConflict(null)
      onUpdated(next)
      if (applied) onApplied()
    } catch (err) {
      handleDecisionError(err, setConflict, setError)
    } finally {
      setBusy(false)
    }
  }

  return {
    busy,
    error,
    conflict,
    steerOpen,
    setSteerOpen,
    feedback,
    setFeedback,
    apply: () =>
      run(async () => (await applyProposal(spaceId, proposal.id)).proposal, true),
    reject: () => run(async () => (await rejectProposal(spaceId, proposal.id)).proposal),
    steer: () => {
      const text = feedback.trim()
      if (!text) {
        setError('Steer needs feedback text.')
        return Promise.resolve()
      }
      return run(async () => (await steerProposal(spaceId, proposal.id, text)).proposal)
    },
  }
}

function handleDecisionError(
  err: unknown,
  setConflict: (value: ProposalConflict | null) => void,
  setError: (value: string | null) => void,
) {
  const mapped = err instanceof PolvoApiError ? err.mapped : mapUnknownError(err)
  if (mapped.code === 'stale_base') {
    setConflict({ message: mapped.message, repair: mapped.repair })
    setError(null)
    return
  }
  setError(mapped.message)
}
