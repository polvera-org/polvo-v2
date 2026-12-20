import type { Agent, Item } from '../../shared/model'
import type { SpaceUsageSummaryResponse } from '../../api'
import { useOverviewUsage } from './useOverviewUsage'
import { OverviewMetricsSection } from './OverviewMetricsSection'
import { OverviewLowerSection } from './OverviewLowerSection'
import './overview.css'

export function Overview({
  agents,
  open,
  space,
  fee,
  usage: liveUsage,
}: {
  agents: Agent[]
  open: (item: Item) => void
  space: string
  fee: number
  usage: SpaceUsageSummaryResponse | null
}) {
  const usage = useOverviewUsage(fee, liveUsage)
  const active = agents.filter((agent) => agent.status === 'working')
  const waitingAgents = agents.filter((agent) => agent.status === 'attention')
  return (
    <main className="overview">
      <header className="overview-heading">
        <div>
          <div className="overview-eyebrow">SPACE OVERVIEW</div>
          <h1>{space}</h1>
          <p>Your workspace at a glance</p>
        </div>
        <div className="overview-period">
          Month to date <span>{usage.month}</span>
        </div>
      </header>
      <OverviewMetricsSection
        agents={agents}
        active={active}
        waiting={waitingAgents.length}
        liveUsage={usage.liveUsage}
        inputTokens={usage.inputTokens}
        outputTokens={usage.outputTokens}
        cacheTokens={usage.cacheTokens}
        tokens={usage.tokens}
        charges={usage.charges}
        effectiveFee={usage.effectiveFee}
        costPartial={usage.costPartial}
      />
      <OverviewLowerSection
        active={active}
        waiting={waitingAgents}
        open={open}
        space={space}
        month={usage.month}
        liveUsage={usage.liveUsage}
      />
    </main>
  )
}
