import { ArrowUpRightIcon, CircleNotchIcon } from '@phosphor-icons/react'
import type { Agent, Item } from '../../shared/model'
import type { SpaceUsageSummaryResponse } from '../../api'
import { Avatar } from '../../shared/Avatar'
import type { Account } from '../credentials/Models'
import { OverviewSubscriptions } from './OverviewSubscriptions'
import { activityForAgent } from './overviewActivity'
import { Button } from '../../ui/Button'

export function OverviewLowerSection({
  agents,
  accounts,
  open,
  space,
  month,
  usage,
}: {
  agents: Agent[]
  accounts: Account[]
  open: (item: Item) => void
  space: string
  month: string
  usage: SpaceUsageSummaryResponse
}) {
  const active = agents.filter((agent) => agent.status === 'working')
  const waiting = agents.filter((agent) => agent.status === 'attention')
  return (
    <section className="overview-lower">
      <article className="overview-panel roster-panel">
        <div className="overview-panel-heading">
          <div>
            <h2>Active agents</h2>
            <p>Working in this space</p>
          </div>
          <span className="overview-count">{active.length} active</span>
        </div>
        {active.length ? (
          <OverviewAgentList agents={active} open={open} usage={usage} />
        ) : (
          <div className="overview-empty">
            <span className="overview-empty-mark">
              <CircleNotchIcon size={20} />
            </span>
            <b>All quiet for now</b>
            <span>Start a conversation to see your agents here.</span>
          </div>
        )}
        {waiting.length > 0 && (
          <div className="overview-waiting">
            <p className="pv-muted">Waiting on children</p>
            <OverviewAgentList agents={waiting} open={open} usage={usage} />
          </div>
        )}
      </article>
      <div className="overview-side">
        <OverviewSubscriptions accounts={accounts} />
        <div className="overview-footnote">
          <span>
            Numbers reflect available records for <b>{space}</b>.
          </span>
          <span>{`Recorded usage · ${month}`}</span>
        </div>
      </div>
    </section>
  )
}

function OverviewAgentList({
  agents,
  open,
  usage,
}: {
  agents: Agent[]
  open: (item: Item) => void
  usage: SpaceUsageSummaryResponse
}) {
  return (
    <div className="overview-roster">
      {agents.map((agent) => {
        const activity = activityForAgent(usage, agent.id)
        return (
          <Button
            className="overview-agent"
            key={agent.id}
            onClick={() =>
              open({
                kind: 'chat',
                id: agent.id,
                thread: activity?.thread_id && activity.thread_id !== 'main' ? activity.thread_id : undefined,
              })
            }
          >
            <Avatar agent={agent} size={42} />
            <span className="overview-agent-info">
              <b>{agent.name}</b>
              <small>{activity?.task || agent.role}</small>
            </span>
            <span className="overview-agent-model">{agent.model}</span>
            <ArrowUpRightIcon className="overview-agent-arrow" size={17} />
          </Button>
        )
      })}
    </div>
  )
}
