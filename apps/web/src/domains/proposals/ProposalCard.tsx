import type { ProposalRecord } from '../../api'
import { proposalOutcomeLabel, replacementForSuperseded } from './proposalGroups'
import { ProposalCardDiff } from './ProposalCardDiff'
import { ProposalCompare } from './ProposalCompare'
import { useProposalDecision } from './useProposalDecision'
import { Button } from '../../ui/Button'
import { Textarea } from '../../ui/Input'
import { Field } from '../../ui/Field'

export function ProposalCard({
  spaceId,
  proposal,
  all,
  onUpdated,
  onApplied,
}: {
  spaceId: string
  proposal: ProposalRecord
  all: ProposalRecord[]
  onUpdated: (next: ProposalRecord) => void
  onApplied: () => void
}) {
  const decision = useProposalDecision({ spaceId, proposal, onUpdated, onApplied })
  const replacement = replacementForSuperseded(proposal, all)
  const pending = proposal.state === 'pending'

  if (!pending) {
    return (
      <article className="pv-proposal-card" data-state={proposal.state} id={`proposal-${proposal.id}`}>
        <details className="pv-proposal-resolved">
          <summary>
            {proposalOutcomeLabel(proposal.state)}
            {proposal.reason ? ` · ${proposal.reason}` : ''}
          </summary>
          <ResolvedBody proposal={proposal} replacement={replacement} />
        </details>
        {proposal.state === 'applied' && (
          <p className="pv-proposal-note">Identity changes take effect on next launch.</p>
        )}
      </article>
    )
  }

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

function ResolvedBody({
  proposal,
  replacement,
}: {
  proposal: ProposalRecord
  replacement: ProposalRecord | null
}) {
  return (
    <div>
      {proposal.state === 'steered' && proposal.steer_feedback && (
        <p className="pv-proposal-note">Feedback: {proposal.steer_feedback}</p>
      )}
      {proposal.state === 'superseded' && replacement && (
        <Button
          className="pv-proposal-link"
          onClick={() => document.getElementById(`proposal-${replacement.id}`)?.scrollIntoView()}
        >
          Replaced by a newer proposal
        </Button>
      )}
      <ProposalCardDiff files={proposal.files} />
    </div>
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
