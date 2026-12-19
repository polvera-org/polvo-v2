import type { RefObject } from 'react'
import type { Agent } from '../../shared/model'
import type { ThreadState, SpaceInfo, ThreadInfo } from '../../api'
import { PlanAttachments } from '../plans/PlanAttachments'
import { ProposalCards, useVisibleProposalCount } from '../proposals/ProposalCards'
import { ChatContextSummary } from './ChatContextSummary'
import { ChatTranscript } from './ChatTranscript'

export function ChatPaneScroll({
  agent,
  space,
  thread,
  state,
  activeRun,
  latestRun,
  activeRunId,
  previewPlan,
  scroll,
}: {
  agent: Agent
  space: SpaceInfo
  thread: ThreadInfo
  state: ThreadState
  activeRun: ThreadState['runs'][number] | undefined
  latestRun: ThreadState['runs'][number] | undefined
  activeRunId: string | null | undefined
  previewPlan: (path: string) => void
  scroll: RefObject<HTMLDivElement | null>
}) {
  const proposalCount = useVisibleProposalCount(agent.id, thread.id)
  const empty = !state.messages.length && !activeRunId
  return (
    <div className="pv-content-scroll" ref={scroll}>
      <ChatContextSummary summary={state.contextSummary} />
      {empty && !proposalCount ? (
        <>
          <div className="pv-content-empty">
            <strong>Connected to {space.name}</strong>
            <span>Send a message to start a live run on {thread.title}.</span>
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
              latestRun={latestRun}
              activeRunId={activeRunId ?? null}
            />
          )}
          <PlanAttachments threadId={thread.id} preview={previewPlan} />
          <ProposalCards agentId={agent.id} threadId={thread.id} />
        </>
      )}
    </div>
  )
}
