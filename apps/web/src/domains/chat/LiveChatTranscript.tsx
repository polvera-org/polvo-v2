import { CircleNotchIcon, WrenchIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import type { LiveThreadState } from '../../api/reducer'
import { ChatMarkdown } from './ChatMarkdown'

export function LiveChatTranscript({
  agent,
  state,
  activeRun,
  latestRun,
  activeRunId,
}: {
  agent: Agent
  state: LiveThreadState
  activeRun: LiveThreadState['runs'][number] | undefined
  latestRun: LiveThreadState['runs'][number] | undefined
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
  return (
    <div className="pv-content-transcript" role="log" aria-label="Conversation">
      <div className="pv-content-date">Today</div>
      {state.messages.map((message) => {
        const run = message.run_id ? state.runs.find((r) => r.id === message.run_id) : undefined
        const tools =
          message.role === 'assistant' && message.run_id
            ? state.tools.filter((t) => t.run_id === message.run_id)
            : []
        const showOutcome =
          message.role === 'assistant' && run?.outcome && run.outcome !== 'succeeded'

        return message.role === 'user' ? (
          <div className="pv-content-user" key={message.id}>
            <div className="pv-content-user-label">You</div>
            <div className="pv-content-bubble">
              <p>{message.text}</p>
            </div>
          </div>
        ) : (
          <div className="pv-content-agent-message" key={message.id}>
            <Avatar agent={agent} size={28} />
            <div className="pv-content-agent-copy">
              <div className="pv-content-byline">{agent.name}</div>
              {tools.length > 0 && (
                <div className="pv-live-tools">
                  {tools.map((tool) => (
                    <span className="pv-live-tool" key={tool.tool_call_id}>
                      <WrenchIcon size={12} />
                      <strong>{tool.name}</strong>
                      <span>· {tool.summary}</span>
                    </span>
                  ))}
                </div>
              )}
              <ChatMarkdown text={message.text} />
              {showOutcome && (
                <span className="pv-live-run-outcome" data-outcome={run.outcome}>
                  {run.outcome}
                </span>
              )}
            </div>
          </div>
        )
      })}
      {activeRun && !state.messages.some((m) => m.run_id === activeRun.id && m.role === 'assistant') && (
        <div className="pv-content-thinking">
          <Avatar agent={agent} size={22} />
          <CircleNotchIcon size={14} />{' '}
          {activeRun.status === 'cancelling' ? `Stopping ${agent.name}…` : `${agent.name} is thinking…`}
        </div>
      )}
      {latestRun &&
        latestRun.outcome &&
        latestRun.outcome !== 'succeeded' &&
        !state.messages.some((m) => m.run_id === latestRun.id && m.role === 'assistant') && (
          <div className="pv-content-agent-message">
            <Avatar agent={agent} size={28} />
            <div className="pv-content-agent-copy">
              <div className="pv-content-byline">{agent.name}</div>
              <span className="pv-live-run-outcome" data-outcome={latestRun.outcome}>
                {latestRun.outcome}
              </span>
            </div>
          </div>
        )}
    </div>
  )
}