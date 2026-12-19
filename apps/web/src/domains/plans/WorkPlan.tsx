import { useEffect, useMemo, useRef, useState } from 'react'
import type { Flow, Task } from './flow'
import type { Agent, Doc, Open } from '../../shared/model'
import { workPlanLayout } from './workPlanLayout'
import { WorkPlanFlowMap } from './WorkPlanFlowMap'
import { WorkPlanTaskDialog } from './WorkPlanTaskDialog'
import { PlanStopButton } from './PlanRunActions'
import './work-plan.css'

type Props = { docs: Doc[]; agents: Agent[]; open: Open }

export function WorkPlan({
  title,
  tasks,
  agents,
  docs,
  open,
  runId,
  graphRevision,
  status,
}: Props & Flow) {
  const [folded, fold] = useState<string[]>([])
  const [selected, select] = useState<Task>()
  const dialog = useRef<HTMLDialogElement>(null)
  const { lines, paths, totalHeight, width } = useMemo(() => workPlanLayout(tasks, folded), [tasks, folded])
  const showTask = (task: Task) => {
    select(task)
    dialog.current?.showModal()
  }
  useEffect(() => {
    if (!selected) return
    const next = tasks.find((task) => task.id === selected.id)
    if (next && next !== selected) select(next)
  }, [selected, tasks])
  return (
    <section className="pv-content-plan" aria-label={title}>
      <PlanStopButton runId={runId} status={status} />
      <WorkPlanFlowMap
        lines={lines}
        paths={paths}
        totalHeight={totalHeight}
        width={width}
        folded={folded}
        fold={fold}
        agents={agents}
        onSelect={showTask}
      />
      <WorkPlanTaskDialog
        dialog={dialog}
        selected={selected}
        tasks={tasks}
        agents={agents}
        docs={docs}
        open={open}
        onSelect={showTask}
        runId={runId}
        graphRevision={graphRevision}
        status={status}
      />
    </section>
  )
}