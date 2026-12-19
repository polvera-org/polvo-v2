import { useEffect, useMemo, useRef, useState } from 'react'
import type { Flow, Task } from './flow'
import type { Agent, Doc, Open } from '../../shared/model'
import { workPlanLayout } from './workPlanLayout'
import { WorkPlanFlowMap } from './WorkPlanFlowMap'
import { WorkPlanTaskDialog } from './WorkPlanTaskDialog'
import { PlanStopButton } from './PlanRunActions'
import { PlanRevisionHistory } from './PlanRevisionHistory'
import { completedPhases } from './completedPhases'
import './work-plan.css'

function sameTask(a: Task, b: Task) {
  return (
    a.id === b.id &&
    a.state === b.state &&
    a.thread === b.thread &&
    a.title === b.title &&
    a.detail === b.detail &&
    a.agent === b.agent
  )
}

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
  revisions,
}: Props & Flow) {
  const [folded, fold] = useState<string[]>([])
  const seenDone = useRef<string[]>([])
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
    if (next && !sameTask(next, selected)) select(next)
  }, [selected, tasks])
  useEffect(() => {
    const done = completedPhases(tasks)
    const newly = done.filter((phase) => !seenDone.current.includes(phase))
    if (!newly.length) return
    seenDone.current = [...seenDone.current, ...newly]
    fold((prev) => [...new Set([...prev, ...newly])])
  }, [tasks])
  return (
    <section className="pv-content-plan" aria-label={title}>
      <PlanStopButton runId={runId} status={status} />
      <PlanRevisionHistory graphRevision={graphRevision} revisions={revisions} />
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
