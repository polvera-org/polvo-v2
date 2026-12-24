import type { Agent } from '../../shared/model'
import { Avatar } from '../../shared/Avatar'
import { Bone } from '../../ui/Bone'

/*
 * A chat before its messages are there. It stands at the foot of the page, where the newest messages will
 * be, with the agent's picture and name, which are known. So a long conversation never looks like a new one.
 */
export function ChatBones({ agent }: { agent: Agent }) {
  return (
    <div className="pv-content-transcript pv-chat-bones bones" role="status" aria-label="Loading the conversation">
      <div className="pv-content-user">
        <div className="pv-content-bubble">
          <Bone width="11rem" />
        </div>
      </div>
      <div className="pv-content-agent-message">
        <Avatar agent={agent} size={28} />
        <div className="pv-content-agent-copy">
          <div className="pv-content-byline">{agent.name}</div>
          <p>
            <Bone width="92%" at={0.1} />
          </p>
          <p>
            <Bone width="78%" at={0.14} />
          </p>
          <p>
            <Bone width="45%" at={0.18} />
          </p>
        </div>
      </div>
    </div>
  )
}
