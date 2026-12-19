import type { RefObject } from 'react'
import type { Agent } from '../../shared/model'
import type { LiveThreadState, SpaceInfo, ThreadInfo } from '../../api'
import { LivePlanAttachments } from '../plans/LivePlanAttachments'
import { LiveProposalCards, useVisibleProposalCount } from '../proposals/LiveProposalCards'
import { LiveChatTranscript } from './LiveChatTranscript'

export function LiveChatPaneScroll({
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
  state: LiveThreadState
  activeRun: LiveThreadState['runs'][number] | undefined
  latestRun: LiveThreadState['runs'][number] | undefined
  activeRunId: string | null | undefined
  previewPlan: (path: string) => void
  scroll: RefObject<HTMLDivElement | null>
}) {
  const proposalCount = useVisibleProposalCount(agent.id, thread.id)
  const empty = !state.messages.length && !activeRunId
  return (
    <div className="pv-content-scroll" ref={scroll}>
      {empty && !proposalCount ? (
        <>
          <div className="pv-content-empty">
            <strong>Connected to {space.name}</strong>
            <span>Send a message to start a live run on {thread.title}.</span>
          </div>
          <LivePlanAttachments threadId={thread.id} preview={previewPlan} />
        </>
      ) : (
        <>
          {!empty && (
            <LiveChatTranscript
              agent={agent}
              state={state}
              activeRun={activeRun}
              latestRun={latestRun}
              activeRunId={activeRunId ?? null}
            />
          )}
          <LivePlanAttachments threadId={thread.id} preview={previewPlan} />
          <LiveProposalCards agentId={agent.id} threadId={thread.id} />
        </>
      )}
    </div>
  )
}
