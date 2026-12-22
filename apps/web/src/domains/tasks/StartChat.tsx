import { ChatCircleIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Menu } from '../../ui/Menu'
import { assignedAgent } from './TaskAssignee'

/** Opens a new chat about the task with the agent it is assigned to. Without one, the owner chooses. */
export function StartChat({
  agents,
  assignee,
  start,
}: {
  agents: Agent[]
  assignee?: string
  start: (agent: string) => void
}) {
  if (!agents.length) return null
  const only = agents.length === 1 ? agents[0] : assignedAgent(agents, assignee)
  const words = (
    <>
      <ChatCircleIcon />
      <span>Start chat</span>
    </>
  )
  if (only)
    return (
      <Button variant="quiet" className="task-chat" title={`Start a chat with ${only.name}`} onClick={() => start(only.id)}>
        {words}
      </Button>
    )
  return (
    <Menu
      variant="quiet"
      className="task-chat"
      label="Start chat"
      items={agents.map((agent) => ({
        name: agent.name,
        icon: <Avatar agent={agent} size={20} />,
        run: () => start(agent.id),
      }))}
    >
      {words}
    </Menu>
  )
}
