import { ArrowUpRightIcon, CircleNotchIcon } from '@phosphor-icons/react'
import type { Agent, Item } from '../../shared/model'
import { Avatar } from '../../shared/Avatar'
import { OverviewQuotaDemo } from './OverviewQuotaDemo'

export function OverviewLowerSection({
  active,
  open,
  demo,
  space,
  month,
}: {
  active: Agent[]
  open: (item: Item) => void
  demo: boolean
  space: string
  month: string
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
          <div className="overview-roster">
            {active.map((agent) => (
              <button className="overview-agent" key={agent.id} onClick={() => open({ kind: 'chat', id: agent.id })}>
                <Avatar agent={agent} size={42} />
                <span className="overview-agent-info">
                  <b>{agent.name}</b>
                  <small>{agent.role}</small>
                </span>
                <span className="overview-agent-model">{agent.model}</span>
                <ArrowUpRightIcon className="overview-agent-arrow" size={17} />
              </button>
            ))}
          </div>
        ) : (
          <div className="overview-empty">
            <span className="overview-empty-mark">
              <CircleNotchIcon size={20} />
            </span>
            <b>All quiet for now</b>
            <span>Start a conversation to see your agents here.</span>
          </div>
        )}
      </article>
      <div className="overview-side">
        {demo ? (
          <OverviewQuotaDemo />
        ) : (
          <article className="overview-panel">
            <h2>Subscription usage</h2>
            <p>No subscriptions connected in this space.</p>
          </article>
        )}
        <div className="overview-footnote">
          <span>
            Numbers reflect available records for <b>{space}</b>.
          </span>
          <span>Demo data · {month}</span>
        </div>
      </div>
    </section>
  )
}