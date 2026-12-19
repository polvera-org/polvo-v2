import type { OverviewProps } from './Overview.types'
import { useOverviewUsage } from './useOverviewUsage'
import { OverviewMetricsSection } from './OverviewMetricsSection'
import { OverviewLowerSection } from './OverviewLowerSection'
import { applyActivity } from './overviewActivity'
import './overview.css'

export function OverviewBody({ agents, open, space, fee }: OverviewProps) {
  const usage = useOverviewUsage(fee)
  const liveAgents = applyActivity(agents, usage.liveUsage)
  const active = liveAgents.filter((agent) => agent.status === 'working')
  const waitingAgents = liveAgents.filter((agent) => agent.status === 'attention')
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
        agents={liveAgents}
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
