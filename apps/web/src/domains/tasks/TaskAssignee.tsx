import { CaretDownIcon, UserCircleDashedIcon, UserIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import { Menu } from '../../ui/Menu'
import './assignee.css'

export const assignedAgent = (agents: Agent[], assignee?: string) =>
  agents.find(({ id }) => id.toLowerCase() === assignee?.toLowerCase())

const You = () => (
  <span className="task-you">
    <UserIcon className="task-you-icon" weight="bold" />
  </span>
)

/** The picture and the name of who should do a task. Without a picture, no agent has that name. */
function personOf(agents: Agent[], assignee?: string) {
  if (!assignee) return { name: 'Nobody', picture: <UserCircleDashedIcon className="task-nobody" /> }
  if (assignee.toLowerCase() === 'owner') return { name: 'You', picture: <You /> }
  const agent = assignedAgent(agents, assignee)
  return agent ? { name: agent.name, picture: <Avatar agent={agent} size={20} /> } : { name: assignee, picture: null }
}

/** Who should do a task, on its row or card. */
export function TaskAssignee({ assignee, agents, open }: { assignee: string; agents: Agent[]; open: () => void }) {
  const { name, picture } = personOf(agents, assignee)
  return (
    <span className="task-assignee" role="img" aria-label={`Assigned to ${name}`} title={name} onClick={open}>
      {picture ?? name}
    </span>
  )
}

/** Who should do the open task, which opens the choice of someone else. */
export function TaskAssigneeMenu({
  assignee,
  agents,
  change,
}: {
  assignee?: string
  agents: Agent[]
  change: (assignee: string | null) => void
}) {
  const { name, picture } = personOf(agents, assignee)
  const choices = [undefined, 'owner', ...agents.map(({ id }) => id)]
  return (
    <Menu
      align="left"
      className="task-status labelled task-assign"
      label={`Assignee of this task: ${name}`}
      items={choices.map((choice) => {
        const { name, picture } = personOf(agents, choice)
        return {
          name,
          icon: picture,
          pressed: choice?.toLowerCase() === assignee?.toLowerCase(),
          run: () => change(choice ?? null),
        }
      })}
    >
      {picture}
      <span className="task-assign-name">{name}</span>
      <CaretDownIcon className="task-status-caret" />
    </Menu>
  )
}
