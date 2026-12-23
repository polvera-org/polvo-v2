import { useEffect, useRef } from 'react'
import { CaretRightIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Chat, Agent, Item, Open } from '../../shared/model'
import { AgentMenu, Status, draggable, statusLabels } from './sidebarShared'
import { ownChats } from '../chat/chatsFromThreads'
import { RosterChatList } from './RosterChatList'
import { Button } from '../../ui/Button'
import { fadeIn } from '../../ui/enter'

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
  const rows = ownChats(chats, agent.id)
  // Chats that were open when the sidebar appeared are just there; only unfolded ones fade in.
  const folded = useRef(false)
  useEffect(() => {
    if (!expanded) folded.current = true
  }, [expanded])
  return (
    <div className="agent-branch">
      <div
        data-lead={lead}
        className={'agent-row ' + (focus?.kind === 'chat' && focus.id === agent.id ? 'chosen' : '')}
      >
        <Button
          {...draggable(item)}
          className="open-agent"
          onClick={(e) => {
            toggleFold(true)
            open(item, e.shiftKey)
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
        </Button>
        <div className="agent-tools">
          <AgentMenu
            name={agent.name}
            create={() => {
              toggleFold(true)
              fresh(agent.id)
            }}
            edit={() => edit(agent.id)}
          />
          <Button
            variant="tool" className="fold-toggle"
            aria-label={`${agent.name}: ${expanded ? 'hide' : 'show'} chats`}
            aria-expanded={expanded}
            onClick={() => toggleFold(!expanded)}
          >
            <CaretRightIcon size={14} className={expanded ? 'turned' : ''} />
          </Button>
        </div>
      </div>
      {expanded && (
        <RosterChatList
          ref={folded.current ? fadeIn : undefined}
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