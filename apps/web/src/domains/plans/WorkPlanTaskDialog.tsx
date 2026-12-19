import { XIcon } from '@phosphor-icons/react'
import type { Task } from './flow'
import type { Agent, Doc, Open } from '../../shared/model'
import { WorkPlanTaskBody } from './WorkPlanTaskBody'

export function WorkPlanTaskDialog({
  dialog,
  selected,
  tasks,
  agents,
  docs,
  open,
  onSelect,
  runId,
  graphRevision,
  status,
}: {
  dialog: React.RefObject<HTMLDialogElement | null>
  selected?: Task
  tasks: Task[]
  agents: Agent[]
  docs: Doc[]
  open: Open
  onSelect: (task: Task) => void
  runId?: string
  graphRevision?: number
  status?: string
}) {
  const current = selected ? (tasks.find((task) => task.id === selected.id) ?? selected) : undefined
  return (
    <dialog
      className="flow-detail"
      ref={dialog}
      aria-label={current?.title}
      onClick={(e) => {
        if (e.target === dialog.current) dialog.current.close()
      }}
    >
      <form method="dialog">
        <header>
          <strong>{current?.title}</strong>
          <button className="tool" aria-label="Close task">
            <XIcon />
          </button>
        </header>
        {current && (
          <WorkPlanTaskBody
            selected={current}
            tasks={tasks}
            agents={agents}
            docs={docs}
            open={open}
            onSelect={onSelect}
            runId={runId}
            graphRevision={graphRevision}
            status={status}
            close={() => dialog.current?.close()}
          />
        )}
      </form>
    </dialog>
  )
}
