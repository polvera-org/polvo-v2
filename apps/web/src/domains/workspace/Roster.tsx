import { PlusIcon, SidebarSimpleIcon } from '@phosphor-icons/react'
import { useState } from 'react'
import { useStored, type Agent, type Chat, type Item, type Open } from '../../shared/model'
import { RailButton, Status } from './sidebarShared'
import { RosterAgentBranch } from './RosterAgentBranch'

export function Roster({
  agents,
  chats,
  focus,
  open,
  add,
  close,
  fresh,
  edit,
}: {
  agents: Agent[]
  chats: Chat[]
  focus: Item | null
  open: Open
  add: () => void
  close: () => void
  fresh: (id: string) => void
  edit: (id: string) => void
}) {
  const working = agents.filter((a) => a.status === 'working').length
  const [folds, setFolds] = useStored<Record<string, boolean>>('chat-folds', { [agents[0].id]: true })
  const [all, setAll] = useState<string[]>([])
  return (
    <aside className="side roster">
      <div className="side-head">
        <strong>Agents</strong>
        <span className="count">{agents.length}</span>
        <span className="spacer" />
        <RailButton title="Create agent" click={add}>
          <PlusIcon />
        </RailButton>
        <RailButton title="Hide agents" click={close}>
          <SidebarSimpleIcon />
        </RailButton>
      </div>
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
        {working > 0 && <Status status="working" />}
        {working} working
      </div>
    </aside>
  )
}
