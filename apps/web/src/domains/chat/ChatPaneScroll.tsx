import { useContext, type RefObject } from 'react'
import type { Agent } from '../../shared/model'
import type { ThreadState, SpaceInfo, ThreadInfo } from '../../api'
import { BackendContext } from '../backend/BackendProvider'
import { ProposalCards, useVisibleProposalCount } from '../proposals/ProposalCards'
import { ChatBones } from './ChatBones'
import { ChatContextSummary } from './ChatContextSummary'
import { ChatTranscript } from './ChatTranscript'
import { OlderMessages } from './OlderMessages'
import type { Team } from './Delegations'
import { useDelegations } from './useDelegations'
import { useWorkflowRuns } from './useWorkflowRuns'
import { Button } from '../../ui/Button'

export function ChatPaneScroll({
  agent,
  space,
  thread,
  state,
  activeRun,
  activeRunId,
  unknown,
  team,
  scroll,
  loadOlder,
  reload,
  loadFocus,
  retryOlder,
  olderFocus,
  suggest,
}: {
  agent: Agent
  space: SpaceInfo
  thread: ThreadInfo
  state: ThreadState
  activeRun: ThreadState['runs'][number] | undefined
  activeRunId: string | null | undefined
  /** There is nothing to show, and no load has said that the chat is empty. */
  unknown: boolean
  team: Team
  scroll: RefObject<HTMLDivElement | null>
  loadOlder: () => void
  reload: () => void
  /** What stands where the owner pressed "Try again" for the chat. */
  loadFocus: RefObject<HTMLButtonElement | null>
  retryOlder: () => void
  /** The same for the older messages. */
  olderFocus: RefObject<HTMLButtonElement | null>
  suggest: (prompt: string) => void
}) {
  const attached = useContext(BackendContext).projects
  // The chat loaded its summary once. The projects of an agent can change while it is open.
  const projects = agent.projects?.filter((alias) => attached.some((p) => p.alias === alias && p.bound))
  const summary = state.contextSummary && { ...state.contextSummary, projects: projects ?? state.contextSummary.projects }
  const prompt = firstPrompt(summary?.projects[0])
  const proposalCount = useVisibleProposalCount(agent.id, thread.id)
  const delegations = useDelegations(space.id, thread.id)
  const workflowRuns = useWorkflowRuns(space.id, thread.id)
  const empty = !state.messages.length && !activeRunId
  return (
    <div className="pv-content-scroll" ref={scroll}>
      <ChatContextSummary summary={summary} />
      {unknown ? (
        state.status === 'error' ? (
          <div className="pv-content-empty" role="status">
            <strong>This conversation did not load</strong>
            <Button className="pv-suggestion" ref={loadFocus} onClick={reload}>
              Try again
            </Button>
          </div>
        ) : (
          <>
            <span className="pv-chat-loading" role="status" ref={loadFocus} tabIndex={-1}>
              Loading the conversation…
            </span>
            <ChatBones agent={agent} />
          </>
        )
      ) : empty && !proposalCount ? (
        <div className="pv-content-empty">
          <strong>Ask {agent.name} anything about {space.name}</strong>
          <span>Or start with this:</span>
          <Button className="pv-suggestion" onClick={() => suggest(prompt)}>
            {prompt}
          </Button>
        </div>
      ) : (
        <>
          <OlderMessages
            older={state.older}
            load={loadOlder}
            retry={retryOlder}
            focus={olderFocus}
            scroll={scroll}
          />
          {!empty && (
            <ChatTranscript
              agent={agent}
              state={state}
              activeRun={activeRun}
              activeRunId={activeRunId ?? null}
              team={team}
              delegations={delegations}
              workflowRuns={workflowRuns}
            />
          )}
        </>
      )}
      {/* Always here, so that a card can still say what was decided when it was the last one. */}
      <ProposalCards agentId={agent.id} threadId={thread.id} />
    </div>
  )
}

/** A first message that shows what an agent can do with what this space already has. */
function firstPrompt(project?: string) {
  return project
    ? `Read the ${project} project and tell me how it is built and what you could help with.`
    : 'Tell me what you can do in this space, and suggest a first thing to work on together.'
}
