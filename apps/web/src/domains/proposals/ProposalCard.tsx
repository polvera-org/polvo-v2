import type { ProposalRecord } from '../../api'
import { ProposalCardDiff } from './ProposalCardDiff'
import { ProposalCompare } from './ProposalCompare'
import { useProposalDecision } from './useProposalDecision'
import { Button } from '../../ui/Button'
import { Textarea } from '../../ui/Input'
import { Field } from '../../ui/Field'

/** What a card says for a moment after the owner decided, before it leaves. */
const DECIDED: Partial<Record<ProposalRecord['state'], string>> = {
  applied: 'Applied. Identity changes take effect on next launch.',
  rejected: 'Rejected.',
  steered: 'Feedback sent.',
}

export function ProposalCard({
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
  const decision = useProposalDecision({ spaceId, proposal, onUpdated, onApplied })

  if (proposal.state !== 'pending')
    return (
      <p className="pv-proposal-card pv-proposal-decided" data-state={proposal.state} role="status">
        {DECIDED[proposal.state] ?? 'Replaced by a newer proposal.'}
      </p>
    )

  return (
    <article className="pv-proposal-card" data-state="pending" id={`proposal-${proposal.id}`}>
      <div className="pv-proposal-kicker">Identity proposal</div>
      <p className="pv-proposal-reason">{proposal.reason || 'The agent proposed an identity change.'}</p>
      {proposal.requested_access.length > 0 && (
        <div className="pv-proposal-access" aria-label="Requested access">
          {proposal.requested_access.map((item) => (
            <span key={item}>{item}</span>
          ))}
        </div>
      )}
      <ProposalCardDiff files={proposal.files} />
      {decision.conflict && (
        <div className="pv-proposal-conflict" role="alert">
          <strong>Current file changed.</strong> {decision.conflict.message} The proposal was not applied.
          {decision.conflict.repair && <div className="pv-proposal-note">{decision.conflict.repair}</div>}
          <ProposalCompare spaceId={spaceId} agentId={proposal.agent_id} files={proposal.files} />
        </div>
      )}
      {decision.error && (
        <div className="pv-proposal-note" role="alert">
          {decision.error}
        </div>
      )}
      <ProposalPendingActions decision={decision} />
    </article>
  )
}

function ProposalPendingActions({
  decision,
}: {
  decision: ReturnType<typeof useProposalDecision>
}) {
  return (
    <>
      <div className="pv-proposal-actions">
        <Button data-kind="apply" disabled={decision.busy} onClick={() => void decision.apply()}>
          Apply
        </Button>
        <Button disabled={decision.busy} onClick={() => void decision.reject()}>
          Reject
        </Button>
        <Button
          disabled={decision.busy}
          aria-expanded={decision.steerOpen}
          onClick={() => decision.setSteerOpen((open) => !open)}
        >
          Steer
        </Button>
      </div>
      {decision.steerOpen && (
        <form
          className="pv-proposal-steer"
          onSubmit={(event) => {
            event.preventDefault()
            void decision.steer()
          }}
        >
          <Field label="Feedback for a replacement">
            <Textarea
              bare
              value={decision.feedback}
              onChange={(event) => decision.setFeedback(event.target.value)}
              aria-label="Steer feedback"
            />
          </Field>
          <p className="pv-proposal-note">Steer sends feedback. It does not apply this change.</p>
          <Button type="submit" disabled={decision.busy || !decision.feedback.trim()}>
            Send feedback
          </Button>
        </form>
      )}
    </>
  )
}
