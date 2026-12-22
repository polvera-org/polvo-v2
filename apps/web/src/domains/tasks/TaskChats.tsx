import { ChatCircleIcon } from '@phosphor-icons/react'
import type { TaskChat } from '../../api'
import { Avatar } from '../../shared/Avatar'
import type { Agent, Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { age } from '../workspace/sidebarShared'

/** The chats that moved a task to another status, the latest first. */
export function TaskChats({ chats, agents, open }: { chats: TaskChat[]; agents: Agent[]; open: Open }) {
  return (
    <section className="task-chats" aria-labelledby="task-chats-title">
      <h3 id="task-chats-title">Chats</h3>
      <ul>
        {chats.map((chat) => {
          const agent = agents.find(({ id }) => id === chat.agent_id)
          const main = chat.title === 'Main'
          const deleted = chat.title === undefined
          const row = (
            <>
              {agent ? <Avatar agent={agent} size={24} /> : <ChatCircleIcon size={24} />}
              <strong>{agent?.name ?? chat.agent_id}</strong>
              <span>{deleted ? 'Deleted chat' : main ? 'Main chat' : chat.title}</span>
              <time dateTime={chat.at} title={new Date(chat.at).toLocaleString()}>
                {age(Date.parse(chat.at))}
              </time>
            </>
          )
          return (
            <li key={chat.thread_id}>
              {agent && !deleted ? (
                <Button
                  title={main ? undefined : chat.title}
                  onClick={() => open({ kind: 'chat', id: agent.id, thread: main ? 'main' : chat.thread_id })}
                >
                  {row}
                </Button>
              ) : (
                <p>{row}</p>
              )}
            </li>
          )
        })}
      </ul>
    </section>
  )
}
