import { CaretRightIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Chat } from '../../shared/chats'
import type { Agent, Item, Open } from '../../shared/model'
import { AgentMenu, Status, draggable, statusLabels } from './sidebarShared'
import { RosterChatList } from './RosterChatList'

export function RosterAgentBranch({
  agent,
  lead,
  chats,
  focus,
  open,
  expanded,
  toggleFold,
  showAll,
  setShowAll,
  fresh,
  edit,
}: {
  agent: Agent
  lead: boolean
  chats: Chat[]
  focus: Item | null
  open: Open
  expanded: boolean
  toggleFold: (open: boolean) => void
  showAll: boolean
  setShowAll: (fn: (ids: string[]) => string[]) => void
  fresh: (id: string) => void
  edit: (id: string) => void
}) {
  const item: Item = { kind: 'chat', id: agent.id }
  const rows = chats.filter((c) => c.agent === agent.id)
  return (
    <div className="agent-branch">
      <div
        data-lead={lead}
        className={'agent-row ' + (focus?.kind === 'chat' && focus.id === agent.id ? 'chosen' : '')}
      >
        <button
          {...draggable(item)}
          className="open-agent"
          onClick={(e) => {
            toggleFold(true)
            open(item, e.shiftKey, e.detail === 2)
          }}
          title={`${agent.name} · ${statusLabels[agent.status]}`}
        >
          <span className="agent-portrait">
            <Avatar agent={agent} size={lead ? 62 : 40} framed />
            <Status status={agent.status} />
          </span>
          <span className="agent-copy">
            <b>{agent.name}</b>
            <small>{agent.role}</small>
          </span>
        </button>
        <div className="agent-tools">
          <AgentMenu
            name={agent.name}
            create={() => {
              toggleFold(true)
              fresh(agent.id)
            }}
            edit={() => edit(agent.id)}
          />
          <button
            className="tool fold-toggle"
            aria-label={`${agent.name}: ${expanded ? 'hide' : 'show'} chats`}
            aria-expanded={expanded}
            onClick={() => toggleFold(!expanded)}
          >
            <CaretRightIcon size={14} className={expanded ? 'turned' : ''} />
          </button>
        </div>
      </div>
      {expanded && (
        <RosterChatList
          agent={agent}
          item={item}
          rows={rows}
          focus={focus}
          open={open}
          showAll={showAll}
          setShowAll={setShowAll}
        />
      )}
    </div>
  )
}