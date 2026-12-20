import { CrownSimpleIcon, PlusIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'

export function AgentPicker({
  agents,
  selected,
  select,
  create,
}: {
  agents: Agent[]
  selected: string
  select: (id: string) => void
  create: () => void
}) {
  return (
    <div className="agent-picks">
      {agents.map((a) => (
        <Button
          key={a.id}
          className={a.id === selected ? 'chosen' : ''}
          aria-pressed={a.id === selected}
          aria-description={a === agents[0] ? 'Main agent' : undefined}
          onClick={() => select(a.id)}
        >
          <Avatar agent={a} size={27} />
          {a.name}
          {a === agents[0] && (
            <span className="main-badge" aria-hidden="true">
              <CrownSimpleIcon weight="fill" />
              Main
            </span>
          )}
        </Button>
      ))}
      <Button onClick={create}>
        <PlusIcon />
        Add agent
      </Button>
    </div>
  )
}
