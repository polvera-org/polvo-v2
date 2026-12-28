import { useContext, type Ref } from 'react'
import { ChatCircleIcon, ChatsIcon, HouseIcon } from '@phosphor-icons/react'
import type { Chat, Agent, Item, Open } from '../../shared/model'
import { BackendContext } from '../backend/BackendProvider'
import { chatHasPendingProposal } from '../proposals/proposalGroups'
import { age, draggable } from './sidebarShared'
import '../proposals/proposals.css'
import { Button } from '../../ui/Button'
import { ChatMenu } from './DeleteChat'

export function RosterChatList({
  ref,
  agent,
  item,
  rows,
  focus,
  open,
  showAll,
  setShowAll,
}: {
  ref?: Ref<HTMLUListElement>
  agent: Agent
  item: Item
  rows: Chat[]
  focus: Item | null
  open: Open
  showAll: boolean
  setShowAll: (fn: (ids: string[]) => string[]) => void
}) {
  const live = useContext(BackendContext)
  const pending =
    live.status === 'authed' && live.gitSpace
      ? live.proposals.filter((proposal) => proposal.state === 'pending')
      : []
  const threads = live.space?.threads ?? []

  return (
    <ul ref={ref} className="chat-tree" aria-label={agent.name + ' chats'}>
      {(showAll ? rows : rows.slice(0, 5)).map((c) => {
        const chat = { ...item, thread: c.thread }
        const selected =
          focus?.kind === 'chat' && focus.id === agent.id && (focus.thread ?? 'main') === c.thread
        const Mark = c.thread === 'main' ? HouseIcon : ChatCircleIcon
        const marked = chatHasPendingProposal({ agent: agent.id, thread: c.thread }, pending, threads)
        return (
          <li key={c.thread}>
            <Button
              {...draggable(chat)}
              aria-current={selected ? 'page' : undefined}
              title={marked ? `${c.title} · pending identity proposal` : c.title}
              onClick={(e) => open(chat, e.shiftKey)}
            >
              <Mark size={15} weight={selected ? 'fill' : 'regular'} />
              <span>{c.title}</span>
              {marked && (
                <i className="pv-proposal-marker" aria-label="Pending identity proposal" />
              )}
              <time>{age(c.updated)}</time>
            </Button>
            {c.thread !== 'main' && <ChatMenu chat={c} open={() => open(chat)} />}
          </li>
        )
      })}
      {rows.length > 5 && (
        <li>
          <Button
            className="all-chats"
            aria-expanded={showAll}
            onClick={() => setShowAll((ids) => (showAll ? ids.filter((id) => id !== agent.id) : [...ids, agent.id]))}
          >
            <ChatsIcon size={15} />
            {showAll ? 'Show less' : 'Show more'}
            <small>{rows.length}</small>
          </Button>
        </li>
      )}
    </ul>
  )
}
