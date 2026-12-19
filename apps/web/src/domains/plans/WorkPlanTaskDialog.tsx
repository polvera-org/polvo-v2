import { ChatCircleIcon, FileTextIcon, XIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Task } from './flow'
import type { Agent, Doc, Open } from '../../shared/model'
import { WorkPlanIndicator } from './WorkPlanIndicator'

export function WorkPlanTaskDialog({
  dialog,
  selected,
  tasks,
  agents,
  docs,
  open,
  onSelect,
}: {
  dialog: React.RefObject<HTMLDialogElement | null>
  selected?: Task
  tasks: Task[]
  agents: Agent[]
  docs: Doc[]
  open: Open
  onSelect: (task: Task) => void
}) {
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
              {agent?.name ?? selected.agent} · {selected.phase} <WorkPlanIndicator state={selected.state} />
              {selected.state}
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
              {artifact && link(artifact)}
              {agent && (
                <button
                  type="button"
                  onClick={() => {
                    dialog.current?.close()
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
        )}
      </form>
    </dialog>
  )
}