import type { CSSProperties } from 'react'
import { Bone } from '../../ui/Bone'
import type { LimitGauge } from './limitGauges'
import './limits.css'

const CENTER = 30
const RADIUS = 25

/** A point of the circle. The bar starts at the bottom left and goes round to the bottom right. */
function point(percent: number, radius: number) {
  const angle = ((135 + 2.7 * percent) * Math.PI) / 180
  return [Math.cos(angle), Math.sin(angle)].map((side) => (CENTER + radius * side).toFixed(2))
}

const [START, END] = [point(0, RADIUS), point(100, RADIUS)]
const ARC = `M${START} A${RADIUS} ${RADIUS} 0 1 1 ${END}`

function Line({ className, at, from, to }: { className: string; at: number; from: number; to: number }) {
  const [[x1, y1], [x2, y2]] = [point(at, RADIUS + from), point(at, RADIUS + to)]
  return <line className={className} x1={x1} y1={y1} x2={x2} y2={y2} />
}

function Gauge({ used, passed, value }: LimitGauge) {
  // Next to the end of the bar a cut would hide it, so there the mark stands outside.
  const near = passed !== undefined && Math.abs(used - passed) < 6
  return (
    <span className="gauge">
      <svg viewBox="0 0 60 60">
        <path className="gauge-track" d={ARC} />
        {used > 0 && (
          <>
            <circle className="gauge-start" cx={START[0]} cy={START[1]} r="3" />
            <path className="gauge-used" d={ARC} pathLength="100" strokeDasharray={`${used} 100`} />
          </>
        )}
        {passed !== undefined && (
          <>
            {!near && <Line className="gauge-now-cut" at={passed} from={-3.6} to={3.6} />}
            <Line className="gauge-now" at={passed} from={near ? 4 : -3} to={near ? 9 : 7} />
          </>
        )}
      </svg>
      <span className="gauge-value">{value}</span>
    </span>
  )
}

/** Three limits that are still to come: their open bars, a name and a line. */
export function LimitBones({ at }: { at: number }) {
  return (
    <div className="limits">
      <div className="limit-group" style={{ '--n': 3 } as CSSProperties}>
        <ul>
          {[0, 1, 2].map((n) => (
            <li key={n}>
              <div className="limit" style={{ '--at': at + n * 0.1 } as CSSProperties}>
                <span className="gauge">
                  <svg viewBox="0 0 60 60">
                    <path className="gauge-track tide" d={ARC} />
                  </svg>
                </span>
                <span className="limit-name">
                  <Bone width="3.5rem" at={at + n * 0.1} />
                </span>
                <span className="limit-line">
                  <Bone width="4.75rem" at={at + n * 0.1} />
                </span>
              </div>
            </li>
          ))}
        </ul>
      </div>
    </div>
  )
}

/** How much of each limit of a subscription is used. A mark shows where even use would be. */
export function Limits({ gauges }: { gauges: LimitGauge[] }) {
  const groups = [...new Set(gauges.map(({ group }) => group))]
  return (
    <div className="limits">
      {groups.map((group) => {
        const own = gauges.filter((gauge) => gauge.group === group)
        return (
          <div key={group ?? ''} className="limit-group" style={{ '--n': own.length } as CSSProperties}>
            {group && <h3>{group}</h3>}
            <ul>
              {own.map((gauge) => (
                <li key={gauge.key}>
                  <div className="limit" data-state={gauge.state} role="img" aria-label={gauge.sentence}>
                    <Gauge {...gauge} />
                    <span className="limit-name">{gauge.name}</span>
                    {gauge.lines.map((line) => (
                      <span key={line} className="limit-line">
                        {line}
                      </span>
                    ))}
                  </div>
                </li>
              ))}
            </ul>
          </div>
        )
      })}
    </div>
  )
}
