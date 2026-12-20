import { Fragment } from 'react'
import { CircleNotchIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import type { ThreadState } from '../../api/reducer'
import { ChatMarkdown } from './ChatMarkdown'
import { RunRows, fileItemsForRun } from './FileSyncRows'

export function ChatTranscript({
  agent,
  state,
  activeRun,
  activeRunId,
}: {
  agent: Agent
  state: ThreadState
  activeRun: ThreadState['runs'][number] | undefined
  activeRunId: string | null | undefined
}) {
  if (!state.messages.length && !activeRunId) {
    return (
      <div className="pv-content-empty">
        <Avatar agent={agent} size={48} />
        <strong>Connected</strong>
        <span>Send a message to start a live run.</span>
      </div>
    )
  }
  // A run can have several messages, or none from the agent. Its rows go with the last one.
  const lastMessages = new Map(state.messages.map((m) => [m.run_id, m.id]))
  return (
    <div className="pv-content-transcript" role="log" aria-label="Conversation">
      <div className="pv-content-date">Today</div>
      {state.messages.map((message) => {
        const runId = lastMessages.get(message.run_id) === message.id ? message.run_id : undefined
        const tools = runId ? state.tools.filter((t) => t.run_id === runId) : []
        const files = runId ? fileItemsForRun(state.fileSyncs, runId) : []
        const outcome = runId && state.runs.find((r) => r.id === runId)?.outcome
        const failure = outcome !== 'succeeded' && outcome
        const isUser = message.role === 'user'

        return (
          <Fragment key={message.id}>
            {isUser && (
              <div className="pv-content-user">
                <div className="pv-content-user-label">You</div>
                <div className="pv-content-bubble">
                  <p>{message.text}</p>
                </div>
              </div>
            )}
            {(!isUser || tools.length > 0 || files.length > 0 || failure) && (
              <div className="pv-content-agent-message">
                <Avatar agent={agent} size={28} />
                <div className="pv-content-agent-copy">
                  <div className="pv-content-byline">{agent.name}</div>
                  <RunRows tools={tools} files={files} />
                  {!isUser && <ChatMarkdown text={message.text} />}
                  {failure && (
                    <span className="pv-run-outcome" data-outcome={failure}>
                      {failure}
                    </span>
                  )}
                </div>
              </div>
            )}
          </Fragment>
        )
      })}
      {activeRun && !state.messages.some((m) => m.run_id === activeRun.id && m.role === 'assistant') && (
        <div className="pv-content-thinking">
          <Avatar agent={agent} size={22} />
          <CircleNotchIcon size={14} />{' '}
          {activeRun.status === 'cancelling' ? `Stopping ${agent.name}…` : `${agent.name} is thinking…`}
        </div>
      )}
    </div>
  )
}
