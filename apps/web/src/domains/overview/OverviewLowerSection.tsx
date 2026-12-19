import { ArrowUpRightIcon, CircleNotchIcon } from '@phosphor-icons/react'
import type { Agent, Item } from '../../shared/model'
import type { SpaceUsageSummaryResponse } from '../../api'
import { Avatar } from '../../shared/Avatar'
import { OverviewQuotaDemo } from './OverviewQuotaDemo'
import { activityForAgent } from './overviewActivity'

export function OverviewLowerSection({
  active,
  waiting,
  open,
  demo,
  space,
  month,
  liveUsage,
}: {
  active: Agent[]
  waiting: Agent[]
  open: (item: Item) => void
  demo: boolean
  space: string
  month: string
  liveUsage: SpaceUsageSummaryResponse | null
}) {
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
          <OverviewAgentList agents={active} open={open} liveUsage={liveUsage} />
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
            <p className="pv-live-muted">Waiting on children</p>
            <OverviewAgentList agents={waiting} open={open} liveUsage={liveUsage} />
          </div>
        )}
      </article>
      <div className="overview-side">
        {demo ? (
          <OverviewQuotaDemo />
        ) : (
          <article className="overview-panel">
            <h2>Subscription usage</h2>
            <p>
              {liveUsage && liveUsage.monthly_subscription_cents > 0
                ? 'Configured monthly fees are included in spend. Quota is not connected.'
                : 'No subscriptions connected in this space.'}
            </p>
          </article>
        )}
        <div className="overview-footnote">
          <span>
            Numbers reflect available records for <b>{space}</b>.
          </span>
          <span>{demo ? `Demo data · ${month}` : `Recorded usage · ${month}`}</span>
        </div>
      </div>
    </section>
  )
}

function OverviewAgentList({
  agents,
  open,
  liveUsage,
}: {
  agents: Agent[]
  open: (item: Item) => void
  liveUsage: SpaceUsageSummaryResponse | null
}) {
  return (
    <div className="overview-roster">
      {agents.map((agent) => {
        const activity = activityForAgent(liveUsage, agent.id)
        return (
          <button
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
          </button>
        )
      })}
    </div>
  )
}
