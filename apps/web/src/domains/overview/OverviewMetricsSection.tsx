import { LightningIcon, CoinsIcon } from '@phosphor-icons/react'
import type { SpaceUsageSummaryResponse } from '../../api'
import type { Agent } from '../../shared/model'
import { Avatar } from '../../shared/Avatar'
import type { Account } from '../credentials/Models'
import { PROVIDER_NAMES } from '../credentials/modelAccounts'
import { usd } from './usd'

const listOf = new Intl.ListFormat('en')

export function OverviewMetricsSection({
  agents,
  accounts,
  usage,
}: {
  agents: Agent[]
  accounts: Account[]
  usage: SpaceUsageSummaryResponse
}) {
  const active = agents.filter((agent) => agent.status === 'working')
  const waiting = agents.filter((agent) => agent.status === 'attention')
  const { month_new_input_tokens: input, month_cache_tokens: cache, month_output_tokens: output } = usage
  const charges = usage.month_reported_cost_nanousd / 1_000_000_000
  const fees = accounts.reduce((sum, account) => sum + account.fee, 0)
  const withoutCost = usage.providers_without_cost.map((id) => PROVIDER_NAMES[id] ?? id)
  return (
    <section className="overview-metrics" aria-label="Usage summary">
      <article className="overview-card">
        <div className="overview-card-top">
          <span>Total tokens</span>
          <span className="overview-icon">
            <LightningIcon size={17} weight="duotone" />
          </span>
        </div>
        <strong>{(input + cache + output).toLocaleString()}</strong>
        <div className="overview-parts">
          <span>
            New input <b>{input.toLocaleString()}</b>
          </span>
          <span>
            Cache <b>{cache.toLocaleString()}</b>
          </span>
          <span>
            Output <b>{output.toLocaleString()}</b>
          </span>
        </div>
      </article>
      <article className="overview-card">
        <div className="overview-card-top">
          <span>Monthly spend</span>
          <span className="overview-icon">
            <CoinsIcon size={17} weight="duotone" />
          </span>
        </div>
        <strong>{usd(fees + charges)}</strong>
        <div className="overview-parts">
          <span>
            <i className="spend-dot api-dot" />
            API charges <b>{usd(charges)}</b>
          </span>
          <span>
            <i className="spend-dot fee-dot" />
            Subscription fees <b>{usd(fees)}</b>
          </span>
        </div>
        {withoutCost.length > 0 && (
          <div className="overview-card-note">
            Not included: {listOf.format(withoutCost)} replies that came without a price.
          </div>
        )}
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
          {active.length} working · {usage.active_runs} {usage.active_runs === 1 ? 'run' : 'runs'} · {waiting.length} waiting on children
        </div>
      </article>
    </section>
  )
}
