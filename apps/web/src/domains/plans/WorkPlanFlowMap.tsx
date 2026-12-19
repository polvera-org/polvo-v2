import { CaretDownIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Task, State } from './flow'
import type { Agent } from '../../shared/model'
import type { WorkPlanLayout } from './workPlanLayout'
import { WorkPlanIndicator } from './WorkPlanIndicator'

const pitch = 80
const height = 42

export function WorkPlanFlowMap({
  lines,
  paths,
  totalHeight,
  width,
  folded,
  fold,
  agents,
  onSelect,
}: {
  lines: WorkPlanLayout['lines']
  paths: Map<string, State>
  totalHeight: number
  width: number
  folded: string[]
  fold: React.Dispatch<React.SetStateAction<string[]>>
  agents: Agent[]
  onSelect: (task: Task) => void
}) {
  const owner = (task: Task) => agents.find((a) => a.id === task.agent)
  return (
    <div className="flow-scroll">
      <div className="flow-map" style={{ minWidth: width }}>
        <svg aria-hidden="true" viewBox={`0 0 100 ${totalHeight}`} preserveAspectRatio="none">
          {[...paths].map(([d, state]) => (
            <path key={d} d={d} data-state={state} vectorEffect="non-scaling-stroke" />
          ))}
        </svg>
        {lines.map(({ row, phase, first, canFold, collapsed, uniform, group, rowHeight }) => {
          const toggle = () => fold(collapsed ? folded.filter((p) => p !== phase) : [...folded, phase])
          return (
            <div
              key={row[0].rank}
              className="flow-row"
              style={{ height: rowHeight, paddingTop: collapsed ? 0 : pitch - height }}
            >
              {first &&
                (canFold ? (
                  <button className="flow-phase" aria-expanded={!collapsed} onClick={toggle}>
                    {phase}
                    <CaretDownIcon size={10} />
                  </button>
                ) : (
                  <span className="flow-phase">{phase}</span>
                ))}
              {collapsed ? (
                <button className="flow-summary" onClick={toggle}>
                  <WorkPlanIndicator state="Done" />
                  {group.length} completed
                </button>
              ) : (
                row.map((t) => {
                  const a = owner(t)
                  const label = `${t.title} · ${a?.name ?? t.agent} · ${t.state}`
                  return (
                    <div key={t.id} className="flow-cell">
                      {!uniform && <span className="flow-phase">{t.phase}</span>}
                      <button
                        className="flow-node"
                        title={label}
                        aria-label={label}
                        aria-haspopup="dialog"
                        data-state={t.state}
                        onClick={() => onSelect(t)}
                      >
                        {a && <Avatar agent={a} size={26} />}
                        <span className="flow-label">{t.title}</span>
                        <WorkPlanIndicator state={t.state} />
                      </button>
                    </div>
                  )
                })
              )}
            </div>
          )
        })}
      </div>
    </div>
  )
}