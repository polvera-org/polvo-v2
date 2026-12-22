import { XIcon } from '@phosphor-icons/react'
import type { TaskSummary } from '../../api'
import type { Agent } from '../../shared/model'
import { Avatar } from '../../shared/Avatar'
import { Button } from '../../ui/Button'
import { StatusIcon } from '../tasks/TaskStatusMenu'
import type { Day } from './days'
import type { ChatInfo } from './Overview'
import { Dot, OverviewRow } from './OverviewRow'
import type { DoneTask } from './turns'
import { capital, clock, count, dayAndMonth, duration, weekday } from './words'

function doneBy({ actor, work }: DoneTask, nameOf: (id: string) => string) {
  if (actor === 'owner') return 'Done by you'
  if (actor === 'agent') return 'Done by an agent'
  return `Done by ${nameOf(actor)}${work ? ` · ${duration(work.time)} in ${count(work.chats, 'chat')}` : ''}`
}

/** The tasks that were done on a day, and the chats that worked. */
export function PickedDay({
  day,
  tasks,
  agents,
  chatOf,
  openChat,
  openTask,
  close,
}: {
  day: Day
  tasks: TaskSummary[]
  agents: Agent[]
  chatOf: (thread?: string) => ChatInfo | undefined
  openChat: (agent: string, thread?: string) => void
  openTask: (id: string) => void
  close: () => void
}) {
  const agentOf = (id: string) => agents.find((agent) => agent.id === id)
  const nameOf = (id: string) => agentOf(id)?.name ?? id
  const work = day.turns ? `${duration(day.worked)} of work in ${count(day.turns, 'turn')}` : 'no agent worked'
  const sum = day.counted ? `${count(day.done.length, 'task')} done · ${work}` : work
  return (
    <div className="overview-picked">
      <div className="overview-picked-head">
        <div aria-live="polite">
          <h3>
            {weekday(day.date)} {dayAndMonth(day.date)}
          </h3>
          <p>{capital(sum)}</p>
        </div>
        <Button variant="quiet" onClick={close}>
          All 14 days <XIcon />
        </Button>
      </div>
      <ul>
        {day.done.map((task) => (
          <OverviewRow
            key={task.id + task.at}
            picture={<StatusIcon status="done" />}
            title={
              task.deleted ? (
                <>
                  {task.title}
                  <Dot />
                  <span>deleted</span>
                </>
              ) : (
                (tasks.find(({ id }) => id === task.id)?.title ?? task.title)
              )
            }
            meta={clock(new Date(task.at))}
            open={task.deleted ? undefined : () => openTask(task.id)}
          >
            <span className="overview-line">{doneBy(task, nameOf)}</span>
          </OverviewRow>
        ))}
        {day.chats.map(({ agent: id, thread, turns, unfinished, time }) => {
          const agent = agentOf(id)
          const chat = chatOf(thread)
          return (
            <OverviewRow
              key={thread}
              picture={agent && <Avatar agent={agent} size={28} />}
              title={
                <>
                  {nameOf(id)}
                  <Dot />
                  <span>{chat?.title ?? 'Chat'}</span>
                </>
              }
              meta={duration(time)}
              open={() => openChat(id, chat?.thread)}
            >
              <span className="overview-line">
                {count(turns, 'turn')}
                {unfinished > 0 && `, ${unfinished} did not finish`}
              </span>
            </OverviewRow>
          )
        })}
      </ul>
    </div>
  )
}
