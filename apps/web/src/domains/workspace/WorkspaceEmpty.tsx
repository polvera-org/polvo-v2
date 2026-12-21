import { FolderOpenIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'

export function EmptyWorkspace({
  agents,
  openChat,
  browseFiles,
}: {
  agents: Agent[]
  openChat: (id: string) => void
  browseFiles?: () => void
}) {
  const [lead, ...team] = agents
  function choice(agent: Agent) {
    const main = agent === lead
    return (
      <Button
        key={agent.id}
        className={main ? 'pw-person pw-lead' : 'pw-person'}
        onClick={() => openChat(agent.id)}
        aria-label={`Open chat with ${agent.name}`}
      >
        <Avatar agent={agent} size={main ? 128 : 76} />
        <strong>{agent.name}</strong>
        <small>{agent.role}</small>
      </Button>
    )
  }
  return (
    <section className="pw-empty" aria-label="Your team">
      <h2>Who do you need?</h2>
      {lead && choice(lead)}
      {team.length > 0 && <div className="pw-team">{team.map(choice)}</div>}
      {browseFiles && (
        <Button className="pw-browse" onClick={browseFiles}>
          <FolderOpenIcon size={18} />
          Or browse your files
        </Button>
      )}
    </section>
  )
}