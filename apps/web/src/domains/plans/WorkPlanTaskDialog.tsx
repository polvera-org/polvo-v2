import { ChatCircleIcon, FileTextIcon, XIcon } from '@phosphor-icons/react'
import type { Task } from './flow'
import type { Agent, Doc, Open } from '../../shared/model'
import { Avatar } from '../../shared/Avatar'
import { PlanRetryButton } from './PlanRunActions'
import { WorkPlanIndicator } from './WorkPlanIndicator'
import { Button } from '../../ui/Button'
import { Dialog } from '../../ui/Dialog'

export function WorkPlanTaskDialog({
  selected,
  close,
  tasks,
  agents,
  docs,
  open,
  onSelect,
  runId,
  graphRevision,
  status,
}: {
  selected?: Task
  close: () => void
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
    <Dialog className="flow-detail" open={Boolean(selected)} close={close} aria-label={current?.title}>
      <form>
        <header>
          <strong>{current?.title}</strong>
          <Button variant="tool" aria-label="Close task" onClick={close}>
            <XIcon />
          </Button>
        </header>
        {current && (
          <TaskDetails
            selected={current}
            tasks={tasks}
            agents={agents}
            docs={docs}
            open={open}
            onSelect={onSelect}
            runId={runId}
            graphRevision={graphRevision}
            status={status}
            close={close}
          />
        )}
      </form>
    </Dialog>
  )
}

function TaskDetails({
  selected,
  tasks,
  agents,
  docs,
  open,
  onSelect,
  runId,
  graphRevision,
  status,
  close,
}: {
  selected: Task
  tasks: Task[]
  agents: Agent[]
  docs: Doc[]
  open: Open
  onSelect: (task: Task) => void
  runId?: string
  graphRevision?: number
  status?: string
  close: () => void
}) {
  const agent = agents.find((a) => a.id === selected.agent)
  const artifact = docs.find((d) => d.path === selected.artifact)
  const blocked = selected.depends_on.some((id) => tasks.find((t) => t.id === id)?.state !== 'Done')
  return (
    <>
      <div className="flow-owner" data-state={selected.state}>
        {agent && <Avatar agent={agent} size={30} />}
        {[agent?.name ?? selected.agent, selected.phase].filter(Boolean).join(' · ')}{' '}
        <WorkPlanIndicator state={selected.state} />
        {selected.state !== 'Waiting' ? selected.state : blocked ? 'Waiting on dependencies' : 'Not started'}
      </div>
      {selected.detail && <p>{selected.detail}</p>}
      {selected.depends_on.length > 0 && (
        <div className="flow-deps">
          Depends on
          {selected.depends_on.map((id) => {
            const dep = tasks.find((t) => t.id === id)!
            return (
              <Button key={id} data-state={dep.state} onClick={() => onSelect(dep)}>
                <WorkPlanIndicator state={dep.state} />
                {dep.title}
              </Button>
            )
          })}
        </div>
      )}
      <footer>
        <PlanRetryButton
          runId={runId}
          nodeId={selected.id}
          graphRevision={graphRevision}
          failed={selected.state === 'Failed'}
          runStatus={status}
        />
        {artifact && (
          <Button
            onClick={() => {
              close()
              open({ kind: 'file', id: artifact.path })
            }}
          >
            <FileTextIcon size={14} />
            {artifact.path.split('/').at(-1)}
          </Button>
        )}
        {selected.agent && (
          <Button
            onClick={() => {
              close()
              open(
                selected.thread
                  ? { kind: 'chat', id: selected.agent, thread: selected.thread }
                  : { kind: 'chat', id: selected.agent },
                Boolean(selected.thread),
              )
            }}
          >
            <ChatCircleIcon size={15} />
            {selected.thread ? 'Open conversation' : `Chat with ${agent?.name ?? selected.agent}`}
          </Button>
        )}
      </footer>
    </>
  )
}
