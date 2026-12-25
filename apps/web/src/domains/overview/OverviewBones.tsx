import type { CSSProperties } from 'react'
import { Bone } from '../../ui/Bone'
import { DAYS } from './days'
import { LimitBones } from './Limits'
import { FIRST } from './NeedsYou'
import { OverviewRow } from './OverviewRow'
import { dayStart, month, weekday } from './words'

/*
 * Each section before its answer is there. What is known stands as it will stay: the titles, the dates,
 * the labels. The rest is bones in the places and sizes of the real thing, so nothing moves when it comes.
 */

/** As many rows as showed the last time, or the line that says that nothing does. */
export function NeedsBones({ needs }: { needs: number }) {
  if (needs)
    return (
      <section className="overview-wide overview-needs bones" aria-hidden>
        <h2>
          Needs you <Bone width={20} height={20} />
        </h2>
        <ul>
          {Array.from({ length: Math.min(needs, FIRST) }, (_, n) => (
            <OverviewRow
              key={n}
              picture={<Bone width={28} height={28} />}
              title={<Bone width={`${14 - (n % 3) * 2}rem`} at={0.08} />}
            >
              <span className="overview-line">
                <Bone width={`${10 + (n % 2) * 3}rem`} at={0.12} />
              </span>
            </OverviewRow>
          ))}
        </ul>
        {needs > FIRST && (
          <div className="overview-show-all">
            <Bone width="5.75rem" height={34} at={0.05} />
          </div>
        )}
      </section>
    )
  return (
    <section className="overview-wide bones" aria-hidden>
      <p className="overview-calm">
        <Bone width={18} height={18} />
        <span>
          <Bone width="15rem" at={0.05} />
        </span>
      </p>
    </section>
  )
}

export function AgentsBones({ agents }: { agents: number }) {
  return (
    <section className="bones" aria-hidden>
      <h2>Agents</h2>
      <ul>
        {Array.from({ length: agents }, (_, n) => (
          <OverviewRow
            key={n}
            picture={<Bone width={28} height={28} />}
            title={<Bone width={`${4 + (n % 3)}rem`} at={0.08} />}
          >
            <span className="overview-line">
              <Bone width={`${11 - (n % 2) * 2}rem`} at={0.12} />
            </span>
          </OverviewRow>
        ))}
      </ul>
      <div className="overview-foot">
        <span>
          <Bone width="9rem" at={0.05} />
        </span>
      </div>
    </section>
  )
}

/** How high the bar of a day stands while nothing is known: one swell across the 14 days. */
const swell = (day: number, shift: number) => 34 + 22 * Math.sin((day / DAYS) * 2 * Math.PI + shift)

export function DaysBones({ now, quiet }: { now: number; quiet: boolean }) {
  // As long as the two sentences that stand here instead of a chart, so that they wrap where those do.
  if (quiet)
    return (
      <section className="bones" aria-hidden>
        <h2>Last 14 days</h2>
        <p className="overview-caption">
          <b>
            <Bone width="7.5rem" at={0.4} />
          </b>
          <span>
            <Bone width="14.5rem" at={0.6} />
          </span>
        </p>
        <p className="overview-caption">
          <span>
            <Bone width="15.5rem" at={0.45} />
          </span>
        </p>
      </section>
    )
  return (
    <section className="bones" aria-hidden>
      <h2>Last 14 days</h2>
      <div className="overview-chart">
        {[0.4, 0.45].map((at) => (
          <p key={at} className="overview-caption">
            <b>
              <Bone width="6.5rem" at={at} />
            </b>
            <Bone width="8.5rem" at={at + 0.2} />
          </p>
        ))}
        {Array.from({ length: DAYS }, (_, n) => {
          const date = dayStart(now, n + 1 - DAYS)
          const at = { '--at': 0.4 + (0.6 * n) / DAYS } as CSSProperties
          return (
            <div key={n} className="overview-day" data-today={n === DAYS - 1}>
              <span className="overview-band">
                <i data-bar="bone" style={{ ...at, height: `${swell(n, 2)}%` }} />
              </span>
              <span className="overview-band">
                <i data-bar="bone" style={{ ...at, height: `${swell(n, 0)}%` }} />
              </span>
              <span className="overview-axis">
                <span>{weekday(date)[0]}</span>
                <span className="overview-date">{date.getDate()}</span>
              </span>
            </div>
          )
        })}
      </div>
      <p className="overview-hint">
        <Bone width="19rem" at={0.5} />
      </p>
    </section>
  )
}

export function MonthBones({ now }: { now: number }) {
  return (
    <section className="overview-wide overview-month bones" aria-hidden>
      <div>
        <h2>{month(new Date(now))}</h2>
        <p className="overview-total">
          <Bone width="7.5rem" />
        </p>
        <dl>
          <div>
            <dt>Fees</dt>
            <dd>
              <Bone width="3rem" at={0.25} />
            </dd>
          </div>
          <div>
            <dt>Pay per use, so far</dt>
            <dd>
              <Bone width="2.5rem" at={0.25} />
            </dd>
          </div>
        </dl>
      </div>
      <div className="overview-accounts">
        <ul>
          {[7, 5.5].map((width) => (
            <li key={width} className="overview-account">
              <div className="overview-plain">
                <Bone width={18} height={18} at={0.4} />
                <span className="overview-words">
                  <span className="overview-name">
                    <Bone width={`${width}rem`} at={0.45} />
                  </span>
                  <span className="overview-line">
                    <Bone width={`${width + 2}rem`} at={0.45} />
                  </span>
                </span>
              </div>
              <LimitBones at={0.65} />
            </li>
          ))}
        </ul>
      </div>
    </section>
  )
}
