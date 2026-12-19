import { ChatCircleIcon, FileTextIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Task } from './flow'
import type { Agent, Doc, Open } from '../../shared/model'
import { WorkPlanIndicator } from './WorkPlanIndicator'
import { PlanRetryButton } from './PlanRunActions'

export function WorkPlanTaskBody({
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
  return (
    <>
      <div className="flow-owner" data-state={selected.state}>
        {agent && <Avatar agent={agent} size={30} />}
        {agent?.name ?? selected.agent} · {selected.phase} <WorkPlanIndicator state={selected.state} />
        {selected.state === 'Waiting' ? 'Waiting on dependencies' : selected.state}
      </div>
      {selected.detail && <p>{selected.detail}</p>}
      {selected.depends_on.length > 0 && (
        <div className="flow-deps">
          Depends on
          {selected.depends_on.map((id) => {
            const dep = tasks.find((t) => t.id === id)!
            return (
              <button type="button" key={id} data-state={dep.state} onClick={() => onSelect(dep)}>
                <WorkPlanIndicator state={dep.state} />
                {dep.title}
              </button>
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
          <button
            type="button"
            onClick={() => {
              close()
              open({ kind: 'file', id: artifact.path }, false, true)
            }}
          >
            <FileTextIcon size={14} />
            {artifact.path.split('/').at(-1)}
          </button>
        )}
        {agent && (
          <button
            type="button"
            onClick={() => {
              close()
              open(
                selected.thread
                  ? { kind: 'chat', id: selected.agent, thread: selected.thread }
                  : { kind: 'chat', id: agent.id },
                Boolean(selected.thread),
                true,
              )
            }}
          >
            <ChatCircleIcon size={15} />
            {selected.thread ? 'Open conversation' : `Chat with ${agent.name}`}
          </button>
        )}
      </footer>
    </>
  )
}
