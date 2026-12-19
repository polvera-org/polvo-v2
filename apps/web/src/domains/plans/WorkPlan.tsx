import { useMemo, useRef, useState } from 'react'
import { CaretDownIcon, ChatCircleIcon, CheckIcon, FileTextIcon, XIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Flow, Task, State } from './flow'
import type { Agent, Doc, Open } from '../../shared/model'
import './work-plan.css'

type Props = { docs: Doc[]; agents: Agent[]; open: Open }
const pitch = 80
const height = 42

function layout(tasks: Task[], folded: string[]) {
  const rows: Task[][] = []
  for (const task of tasks) (rows[task.rank] ??= []).push(task)
  const positions = new Map<string, { x: number; y: number; bottom: number }>()
  let totalHeight = 0
  const lines = rows
    .map((row) => {
      const phase = row[0].phase
      const group = tasks.filter((t) => t.phase === phase)
      const uniform = row.every((t) => t.phase === phase)
      const rank = row[0].rank
      const first = uniform && !rows[rank - 1]?.every((t) => t.phase === phase)
      const canFold =
        first &&
        group.every((t) => t.state === 'Done' && t.rank >= rank) &&
        rows
          .slice(rank, 1 + Math.max(...group.map((t) => t.rank)))
          .every((r) => r.every((t) => t.phase === phase))
      const collapsed = uniform && folded.includes(phase)
      const rowHeight = collapsed ? 30 : pitch
      return { row, phase, uniform, first, canFold, collapsed, group, rowHeight }
    })
    .filter((line) => !line.collapsed || line.first)
  lines.forEach(({ collapsed, group, row, rowHeight }) => {
    const y = totalHeight + (collapsed ? 0 : pitch - height)
    totalHeight += rowHeight
    const bottom = totalHeight
    if (collapsed) group.forEach((task) => positions.set(task.id, { x: 50, y, bottom }))
    else
      row.forEach((task, j) => positions.set(task.id, { x: (100 * (j + 0.5)) / row.length, y, bottom }))
  })
  const paths = new Map<string, State>()
  for (const task of tasks) {
    const end = positions.get(task.id)!
    for (const dep of task.depends_on) {
      const start = positions.get(dep)!
      if (start.y === end.y) continue
      const top = start.bottom,
        bottom = end.y,
        mid = (top + bottom) / 2
      // Route long edges around intermediate ranks rather than through their nodes.
      const side = start.x < 50 ? 1 : 99
      const path =
        bottom - top > pitch
          ? `M${start.x} ${top} v12 H${side} V${bottom - 12} H${end.x} V${bottom}`
          : `M${start.x} ${top} C${start.x} ${mid + 6} ${end.x} ${mid - 6} ${end.x} ${bottom}`
      paths.set(path, task.state)
    }
  }
  return {
    lines,
    paths,
    totalHeight,
    width: Math.max(...lines.map((l) => (l.collapsed ? 1 : l.row.length))) * 120,
  }
}

function Indicator({ state }: { state: State }) {
  if (state === 'Done') return <CheckIcon size={13} weight="bold" color="#20ab69" />
  if (state === 'Running')
    return (
      <span className="agent-status" data-status="working">
        <i />
        <i />
        <i />
      </span>
    )
  return <i className="flow-dot" />
}

export function WorkPlan({ title, tasks, agents, docs, open }: Props & Flow) {
  const [folded, fold] = useState<string[]>([])
  const [selected, select] = useState<Task>()
  const dialog = useRef<HTMLDialogElement>(null)
  const { lines, paths, totalHeight, width } = useMemo(() => layout(tasks, folded), [tasks, folded])
  const owner = (task: Task) => agents.find((a) => a.id === task.agent)
  const agent = selected && owner(selected)
  const artifact = docs.find((d) => d.path === selected?.artifact)
  const link = (file: Doc) => (
    <button
      type="button"
      onClick={() => {
        dialog.current?.close()
        open({ kind: 'file', id: file.path }, false, true)
      }}
    >
      <FileTextIcon size={14} />
      {file.path.split('/').at(-1)}
    </button>
  )
  return (
    <section className="pv-content-plan" aria-label={title}>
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
                    <Indicator state="Done" />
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
                          onClick={() => {
                            select(t)
                            dialog.current?.showModal()
                          }}
                        >
                          {a && <Avatar agent={a} size={26} />}
                          <span className="flow-label">{t.title}</span>
                          <Indicator state={t.state} />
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
      <dialog
        className="flow-detail"
        ref={dialog}
        aria-label={selected?.title}
        onClick={(e) => {
          if (e.target === dialog.current) dialog.current.close()
        }}
      >
        <form method="dialog">
          <header>
            <strong>{selected?.title}</strong>
            <button className="tool" aria-label="Close task">
              <XIcon />
            </button>
          </header>
          {selected && (
            <>
              <div className="flow-owner" data-state={selected.state}>
                {agent && <Avatar agent={agent} size={30} />}
                {agent?.name ?? selected.agent} · {selected.phase} <Indicator state={selected.state} />
                {selected.state}
              </div>
              {selected.detail && <p>{selected.detail}</p>}
              {selected.depends_on.length > 0 && (
                <div className="flow-deps">
                  Depends on
                  {selected.depends_on.map((id) => {
                    const dep = tasks.find((t) => t.id === id)!
                    return (
                      <button type="button" key={id} data-state={dep.state} onClick={() => select(dep)}>
                        <Indicator state={dep.state} />
                        {dep.title}
                      </button>
                    )
                  })}
                </div>
              )}
              <footer>
                {artifact && link(artifact)}
                {agent && (
                  <button
                    type="button"
                    onClick={() => {
                      dialog.current?.close()
                      open({ kind: 'chat', id: agent.id }, false, true)
                    }}
                  >
                    <ChatCircleIcon size={15} />
                    Chat with {agent.name}
                  </button>
                )}
              </footer>
            </>
          )}
        </form>
      </dialog>
    </section>
  )
}
