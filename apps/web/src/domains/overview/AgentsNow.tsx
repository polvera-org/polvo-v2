import { CaretRightIcon } from '@phosphor-icons/react'
import type { TaskSummary } from '../../api'
import { Avatar } from '../../shared/Avatar'
import { Button } from '../../ui/Button'
import type { AgentRow } from './agentRows'
import type { ChatInfo } from './Overview'
import { Dot, OverviewRow } from './OverviewRow'
import { count, duration } from './words'

function State({ row, now }: { row: AgentRow; now: number }) {
  if (row.state === 'free') return <>Free</>
  if (row.state === 'waiting') return <span className="overview-waiting">Waiting for a plan</span>
  const time = row.since === undefined ? 0 : now - row.since
  return <span className="overview-working">Working{time >= 60_000 && ` ${duration(time)}`}</span>
}

/** What each agent does now, and what waits for it. */
export function AgentsNow({
  rows,
  tasks,
  now,
  chatOf,
  openChat,
  openTasks,
}: {
  rows: AgentRow[]
  tasks: TaskSummary[]
  now: number
  chatOf: (thread?: string) => ChatInfo | undefined
  openChat: (agent: string, thread?: string) => void
  openTasks: () => void
}) {
  const working = rows.filter(({ state }) => state === 'working').length
  const openOnes = tasks.filter(({ status }) => status !== 'done')
  const nobodys = openOnes.filter(({ assignee }) => !assignee).length
  return (
    <section aria-labelledby="overview-agents">
      <h2 id="overview-agents">
        Agents <small>{working ? `${working} working` : 'none working'}</small>
      </h2>
      <ul>
        {rows.map((row) => {
          const [label, what] = row.state === 'working' ? ['Now', row.now] : ['Next', row.state === 'free' && row.next]
          return (
            <OverviewRow
              key={row.agent.id}
              picture={<Avatar agent={row.agent} size={28} />}
              title={row.agent.name}
              open={() => openChat(row.agent.id, chatOf(row.thread)?.thread)}
            >
              <span className="overview-line">
                <State row={row} now={now} />
                <Dot />
                {row.state === 'waiting' ? row.plan : row.assigned ? `${row.assigned} assigned` : 'nothing assigned'}
              </span>
              {what && (
                <span className="overview-line">
                  <span className="overview-subtle">{label}:</span> {what}
                </span>
              )}
            </OverviewRow>
          )
        })}
      </ul>
      <Button className="overview-foot" onClick={openTasks}>
        <span>
          {tasks.length ? (
            <>
              <b>{openOnes.length ? count(openOnes.length, 'open task') : 'No open tasks'}</b>
              {nobodys > 0 && (
                <>
                  <Dot />
                  {nobodys} with nobody assigned
                </>
              )}
            </>
          ) : (
            <>
              <b>No tasks yet.</b> Write the first one down.
            </>
          )}
        </span>
        <CaretRightIcon className="overview-caret" weight="bold" />
      </Button>
    </section>
  )
}
