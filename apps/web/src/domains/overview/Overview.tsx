import type { Agent, Item } from '../../shared/model'
import type { SpaceUsageSummaryResponse } from '../../api'
import type { Account } from '../credentials/Models'
import { OverviewMetricsSection } from './OverviewMetricsSection'
import { OverviewLowerSection } from './OverviewLowerSection'
import './overview.css'

/** `accounts` are the ones billed to this space, or undefined while they are unknown: then no total is true. */
export function Overview({
  agents,
  accounts,
  open,
  space,
  usage,
  failed,
}: {
  agents: Agent[]
  accounts: Account[] | undefined
  open: (item: Item) => void
  space: string
  usage: SpaceUsageSummaryResponse | null
  failed: boolean
}) {
  const month = usage && monthName(usage.month_start)
  return (
    <main className="overview">
      <header className="overview-heading">
        <div>
          <div className="overview-eyebrow">SPACE OVERVIEW</div>
          <h1>{space}</h1>
          <p>Your workspace at a glance</p>
        </div>
        {month && (
          <div className="overview-period">
            Month to date <span>{month}</span>
          </div>
        )}
      </header>
      {usage && month && accounts ? (
        <>
          <OverviewMetricsSection agents={agents} accounts={accounts} usage={usage} />
          <OverviewLowerSection
            agents={agents}
            accounts={accounts}
            open={open}
            space={space}
            month={month}
            usage={usage}
          />
        </>
      ) : failed ? (
        <div className="overview-panel overview-empty" role="alert">
          <b>The numbers did not load</b>
          <span>Reload the page to try again.</span>
        </div>
      ) : (
        <div className="overview-panel overview-empty" role="status">
          Loading the numbers…
        </div>
      )}
    </main>
  )
}

/** The month that began at `start` on the server, also where the browser's clock is still in the month before. */
export function monthName(start: string) {
  const middle = new Date(start)
  middle.setDate(middle.getDate() + 14)
  return middle.toLocaleDateString('en-US', { month: 'long', year: 'numeric' })
}
