import { CheckCircleIcon } from '@phosphor-icons/react'
import type { Agent } from '../../shared/model'
import { Avatar } from '../../shared/Avatar'
import { StatusIcon } from '../tasks/TaskStatusMenu'
import type { ChatInfo } from './Overview'
import type { Need } from './needs'
import { Dot, OverviewRow } from './OverviewRow'
import { when } from './words'

/** What stopped or waits for a yes, and the tasks that do not move. */
export function NeedsYou({
  needs,
  agents,
  now,
  chatOf,
  openChat,
  openTask,
}: {
  needs: Need[]
  agents: Agent[]
  now: number
  chatOf: (thread?: string) => ChatInfo | undefined
  openChat: (agent: string, thread?: string) => void
  openTask: (id: string) => void
}) {
  if (!needs.length)
    return (
      <section className="overview-wide" aria-labelledby="overview-needs">
        <h2 id="overview-needs" className="overview-hidden">
          Needs you
        </h2>
        <p className="overview-calm">
          <CheckCircleIcon /> Nothing stopped. Nothing to approve.
        </p>
      </section>
    )
  return (
    <section className="overview-wide overview-needs" aria-labelledby="overview-needs">
      <h2 id="overview-needs">
        Needs you <span className="overview-count">{needs.length}</span>
      </h2>
      <ul>
        {needs.map((need) => {
          const meta = when(need.at, now)
          if (need.kind === 'task')
            return (
              <OverviewRow
                key={need.key}
                picture={<StatusIcon status={need.why ? 'doing' : 'todo'} />}
                title={
                  <>
                    {need.title}
                    <Dot />
                    <span>{need.state}</span>
                  </>
                }
                meta={meta}
                open={() => openTask(need.task)}
              >
                {need.why && <span className="overview-line">{need.why}</span>}
              </OverviewRow>
            )
          const agent = agents.find(({ id }) => id === need.agent)
          const chat = chatOf(need.thread)
          return (
            <OverviewRow
              key={need.key}
              picture={agent && <Avatar agent={agent} size={28} />}
              title={
                need.kind === 'stopped' ? (
                  <>
                    {agent?.name ?? need.agent} <span className="overview-stopped">stopped</span>
                    <Dot />
                    <span>{chat?.title ?? 'Chat'}</span>
                  </>
                ) : (
                  <>
                    {agent?.name ?? need.agent} proposes a change
                    <Dot />
                    <span>{need.what}</span>
                  </>
                )
              }
              meta={meta}
              open={() => openChat(need.agent, chat?.thread)}
            >
              <span className="overview-line">
                {need.kind === 'stopped' ? need.why : 'Waits for your yes or no.'}
              </span>
            </OverviewRow>
          )
        })}
      </ul>
    </section>
  )
}
