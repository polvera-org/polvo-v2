import { CircleNotchIcon, FileTextIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent, Doc } from '../../shared/model'
import { PlanAttachment } from '../plans/PlanDocument'
import { ChatMarkdown } from './ChatMarkdown'
import { mockConversations, type MockMessage } from './mockChatDemo'

export function MockChatTranscript({
  agent,
  messages,
  thinking,
  plan,
  previewPlan,
  scrollRef,
}: {
  agent: Agent
  messages: MockMessage[]
  thinking: boolean
  plan: Doc | undefined
  previewPlan: (path: string) => void
  scrollRef: React.RefObject<HTMLDivElement | null>
}) {
  return (
    <div className="pv-content-scroll" ref={scrollRef}>
      {!messages.length ? (
        <div className="pv-content-empty">
          <Avatar agent={agent} size={48} />
          <strong>Start a conversation with {agent.name}</strong>
          <span>Ask a question or share what you’re working on.</span>
        </div>
      ) : (
        <div className="pv-content-transcript" role="log" aria-label="Conversation">
          <div className="pv-content-date">Today</div>
          {messages.map((message) =>
            message.from === 'user' ? (
              <div className="pv-content-user" key={message.id}>
                <div className="pv-content-user-label">You</div>
                <div className="pv-content-bubble">
                  {message.text && <p>{message.text}</p>}
                  {message.files?.map((file) => (
                    <span className="pv-content-user-file" key={file}>
                      <FileTextIcon size={14} /> {file}
                    </span>
                  ))}
                </div>
              </div>
            ) : (
              <div className="pv-content-agent-message" key={message.id}>
                <Avatar agent={agent} size={28} />
                <div className="pv-content-agent-copy">
                  <div className="pv-content-byline">{agent.name}</div>
                  <ChatMarkdown
                    text={
                      message.plan && message.id === 'intro-agent'
                        ? mockConversations[0][1]
                        : message.text
                    }
                  />
                  {message.plan && plan && <PlanAttachment doc={plan} preview={previewPlan} />}
                </div>
              </div>
            ),
          )}
          {thinking && (
            <div className="pv-content-thinking">
              <Avatar agent={agent} size={22} />
              <CircleNotchIcon size={14} /> {agent.name} is thinking…
            </div>
          )}
        </div>
      )}
    </div>
  )
}