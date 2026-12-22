import { ChatCircleIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Menu } from '../../ui/Menu'

/** Opens a new chat about the task. With several agents, the owner chooses one. */
export function StartChat({ agents, start }: { agents: Agent[]; start: (agent: string) => void }) {
  if (!agents.length) return null
  const words = (
    <>
      <ChatCircleIcon />
      Start chat
    </>
  )
  if (agents.length === 1)
    return (
      <Button variant="quiet" className="task-chat" onClick={() => start(agents[0].id)}>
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
