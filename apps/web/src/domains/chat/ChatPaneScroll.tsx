import type { RefObject } from 'react'
import type { Agent } from '../../shared/model'
import type { ThreadState, SpaceInfo, ThreadInfo } from '../../api'
import { PlanAttachments } from '../plans/PlanAttachments'
import { ProposalCards, useVisibleProposalCount } from '../proposals/ProposalCards'
import { ChatContextSummary } from './ChatContextSummary'
import { ChatTranscript } from './ChatTranscript'
import type { Team } from './Delegations'
import { useDelegations } from './useDelegations'
import { Button } from '../../ui/Button'

export function ChatPaneScroll({
  agent,
  space,
  thread,
  state,
  activeRun,
  activeRunId,
  previewPlan,
  team,
  scroll,
  suggest,
}: {
  agent: Agent
  space: SpaceInfo
  thread: ThreadInfo
  state: ThreadState
  activeRun: ThreadState['runs'][number] | undefined
  activeRunId: string | null | undefined
  previewPlan: (path: string) => void
  team: Team
  scroll: RefObject<HTMLDivElement | null>
  suggest: (prompt: string) => void
}) {
  // The projects the agent sees in a run, as the context line names them.
  const prompt = firstPrompt(state.contextSummary?.projects[0])
  const proposalCount = useVisibleProposalCount(agent.id, thread.id)
  const delegations = useDelegations(space.id, thread.id)
  const empty = !state.messages.length && !activeRunId
  return (
    <div className="pv-content-scroll" ref={scroll}>
      <ChatContextSummary summary={state.contextSummary} />
      {empty && !proposalCount ? (
        <>
          <div className="pv-content-empty">
            <strong>Ask {agent.name} anything about {space.name}</strong>
            <span>Or start with this:</span>
            <Button className="pv-suggestion" onClick={() => suggest(prompt)}>
              {prompt}
            </Button>
          </div>
          <PlanAttachments threadId={thread.id} preview={previewPlan} />
        </>
      ) : (
        <>
          {!empty && (
            <ChatTranscript
              agent={agent}
              state={state}
              activeRun={activeRun}
              activeRunId={activeRunId ?? null}
              team={team}
              delegations={delegations}
            />
          )}
          <PlanAttachments threadId={thread.id} preview={previewPlan} />
          <ProposalCards agentId={agent.id} threadId={thread.id} />
        </>
      )}
    </div>
  )
}

/** A first message that shows what an agent can do with what this space already has. */
function firstPrompt(project?: string) {
  return project
    ? `Read the ${project} project and tell me how it is built and what you could help with.`
    : 'Tell me what you can do in this space, and suggest a first thing to work on together.'
}
