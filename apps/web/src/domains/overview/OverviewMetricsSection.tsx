import { LightningIcon, CoinsIcon } from '@phosphor-icons/react'
import type { Agent } from '../../shared/model'
import { Avatar } from '../../shared/Avatar'

export function OverviewMetricsSection({
  agents,
  active,
  waiting,
  demo,
  liveUsage,
  inputTokens,
  outputTokens,
  cacheTokens,
  tokens,
  charges,
  effectiveFee,
  costPartial,
}: {
  agents: Agent[]
  active: Agent[]
  waiting: number
  demo: boolean
  liveUsage: import('../../api').SpaceUsageSummaryResponse | null
  inputTokens: number
  outputTokens: number
  cacheTokens: number
  tokens: number
  charges: number
  effectiveFee: number
  costPartial: boolean
}) {
  return (
    <section className="overview-metrics" aria-label="Usage summary">
      <article className="overview-card token-card">
        <div className="overview-card-top">
          <span>Total tokens</span>
          <span className="overview-icon">
            <LightningIcon size={17} weight="duotone" />
          </span>
        </div>
        <strong>{tokens.toLocaleString()}</strong>
        <div className="overview-breakdown">
          <span>
            Input <b>{liveUsage ? inputTokens.toLocaleString() : demo ? '96.2k' : '0'}</b>
          </span>
          <span>
            Output <b>{liveUsage ? outputTokens.toLocaleString() : demo ? '32.3k' : '0'}</b>
          </span>
          <span>
            Cache <b>{liveUsage ? cacheTokens.toLocaleString() : '—'}</b>
          </span>
        </div>
        <div className="overview-card-note">All-time recorded usage</div>
      </article>
      <article className="overview-card">
        <div className="overview-card-top">
          <span>Monthly spend</span>
          <span className="overview-icon">
            <CoinsIcon size={17} weight="duotone" />
          </span>
        </div>
        <strong>${(effectiveFee + charges).toFixed(2)}</strong>
        <div className="overview-spend">
          <span>
            <i className="spend-dot api-dot" />
            API charges <b>${charges.toFixed(2)}</b>
          </span>
          <span>
            <i className="spend-dot fee-dot" />
            Subscription fees <b>${effectiveFee.toFixed(2)}</b>
          </span>
        </div>
        <div className="overview-card-note">
          {costPartial
            ? 'Partial total · some charges were not reported'
            : 'Reported charges + configured fees · USD'}
        </div>
      </article>
      <article className="overview-card">
        <div className="overview-card-top">
          <span>Working now</span>
          <span className="overview-live">
            <i /> Live
          </span>
        </div>
        <strong>
          {active.length}
          <small> / {agents.length} agents</small>
        </strong>
        <div className="overview-active-avatars">
          {active.slice(0, 5).map((agent) => (
            <Avatar key={agent.id} agent={agent} size={27} />
          ))}
          {active.length === 0 && <span className="overview-card-note">No agents currently active</span>}
        </div>
        <div className="overview-card-note">
          {active.length} working · {waiting} waiting on children
        </div>
      </article>
    </section>
  )
}
