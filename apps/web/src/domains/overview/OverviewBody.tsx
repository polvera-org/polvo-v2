import type { Agent } from '../../shared/model'
import type { OverviewProps } from './Overview.types'
import { useOverviewUsage } from './useOverviewUsage'
import { OverviewMetricsSection } from './OverviewMetricsSection'
import { OverviewLowerSection } from './OverviewLowerSection'
import './overview.css'

export function OverviewBody({ agents, open, space, fee, demo }: OverviewProps) {
  const { liveUsage, inputTokens, outputTokens, tokens, charges, effectiveFee, month } = useOverviewUsage(fee, demo)
  const active = agents.filter((agent) => agent.status === 'working')
  const waiting = agents.filter((agent) => agent.status === 'attention').length
  return (
    <main className="overview">
      <header className="overview-heading">
        <div>
          <div className="overview-eyebrow">SPACE OVERVIEW</div>
          <h1>{space}</h1>
          <p>Your workspace at a glance</p>
        </div>
        <div className="overview-period">
          Month to date <span>{month}</span>
        </div>
      </header>
      <OverviewMetricsSection
        agents={agents}
        active={active}
        waiting={waiting}
        demo={demo}
        liveUsage={liveUsage}
        inputTokens={inputTokens}
        outputTokens={outputTokens}
        tokens={tokens}
        charges={charges}
        effectiveFee={effectiveFee}
      />
      <OverviewLowerSection active={active} open={open} demo={demo} space={space} month={month} />
    </main>
  )
}