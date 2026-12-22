import { UsersIcon } from '@phosphor-icons/react'
import { useState, type ReactNode } from 'react'
import { useStored, type Agent, type Chat, type Item, type Open } from '../../shared/model'
import { Status } from './sidebarShared'
import { RosterAgentBranch } from './RosterAgentBranch'
import { Button } from '../../ui/Button'
import { Sidebar } from '../../ui/Sidebar'

export function Roster({
  head,
  agents,
  chats,
  focus,
  open,
  manage,
  fresh,
  edit,
  inert,
}: {
  head: ReactNode
  agents: Agent[]
  chats: Chat[]
  focus: Item | null
  open: Open
  /** Opens the settings of the agents. */
  manage: () => void
  fresh: (id: string) => void
  edit: (id: string) => void
  /** Closed: it stays in the page, out of reach, so that it can slide. */
  inert: boolean
}) {
  const working = agents.filter((a) => a.status === 'working').length
  const [folds, setFolds] = useStored<Record<string, boolean>>('chat-folds', { [agents[0].id]: true })
  const [all, setAll] = useState<string[]>([])
  return (
    <Sidebar name="agents" width={226} className="side roster" inert={inert}>
      {head}
      <div className="side-scroll">
        {agents.map((a) => (
          <RosterAgentBranch
            key={a.id}
            agent={a}
            lead={a === agents[0]}
            chats={chats}
            focus={focus}
            open={open}
            expanded={!!folds[a.id]}
            toggleFold={(value) => setFolds((old) => ({ ...old, [a.id]: value }))}
            showAll={all.includes(a.id)}
            setShowAll={setAll}
            fresh={fresh}
            edit={edit}
          />
        ))}
      </div>
      <div className="side-foot">
        <Button onClick={manage}>
          <UsersIcon size={16} />
          Manage agents
        </Button>
        {working > 0 && (
          <span className="side-working">
            <Status status="working" />
            {working} working
          </span>
        )}
      </div>
    </Sidebar>
  )
}
