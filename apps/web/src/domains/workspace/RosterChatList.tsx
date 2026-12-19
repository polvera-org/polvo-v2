import { ChatCircleIcon, ChatsIcon, HouseIcon } from '@phosphor-icons/react'
import type { Chat } from '../../shared/chats'
import type { Agent, Item, Open } from '../../shared/model'
import { age, draggable } from './sidebarShared'

export function RosterChatList({
  agent,
  item,
  rows,
  focus,
  open,
  showAll,
  setShowAll,
}: {
  agent: Agent
  item: Item
  rows: Chat[]
  focus: Item | null
  open: Open
  showAll: boolean
  setShowAll: (fn: (ids: string[]) => string[]) => void
}) {
  return (
    <ul className="chat-tree" aria-label={agent.name + ' chats'}>
      {(showAll ? rows : rows.slice(0, 5)).map((c) => {
        const chat = { ...item, thread: c.thread }
        const selected =
          focus?.kind === 'chat' && focus.id === agent.id && (focus.thread ?? 'main') === c.thread
        const Mark = c.thread === 'main' ? HouseIcon : ChatCircleIcon
        return (
          <li key={c.thread}>
            <button
              {...draggable(chat)}
              aria-current={selected ? 'page' : undefined}
              title={c.title}
              onClick={(e) => open(chat, e.shiftKey, e.detail === 2)}
            >
              <Mark size={15} weight={selected ? 'fill' : 'regular'} />
              <span>{c.title}</span>
              <time>{age(c.updated)}</time>
            </button>
          </li>
        )
      })}
      {rows.length > 5 && (
        <li>
          <button
            className="all-chats"
            aria-expanded={showAll}
            onClick={() => setShowAll((ids) => (showAll ? ids.filter((id) => id !== agent.id) : [...ids, agent.id]))}
          >
            <ChatsIcon size={15} />
            {showAll ? 'Show less' : 'Show more'}
            <small>{rows.length}</small>
          </button>
        </li>
      )}
    </ul>
  )
}