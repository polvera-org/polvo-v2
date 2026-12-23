import { useContext, useState } from 'react'
import { ChatCircleIcon } from '@phosphor-icons/react'
import type { Delegation, MessageRecord } from '../../api/types'
import { Avatar } from '../../shared/Avatar'
import type { Agent, Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { WorkPlanIndicator } from '../plans/WorkPlanIndicator'
import { BackendContext } from '../backend/BackendProvider'
import { ChatMarkdown } from './ChatMarkdown'

/** Who can be named and opened from a chat. */
export type Team = { agents: Agent[]; open: Open }

/** The work that a turn of this chat gave to teammates: one card, one row for each. */
export function DelegationCards({ delegations, team }: { delegations: Delegation[]; team: Team }) {
  if (!delegations.length) return null
  return (
    <div className="pv-delegation" aria-label="Delegated work">
      {delegations.map((delegation) => (
        <StepRow key={delegation.run_id} delegation={delegation} team={team} />
      ))}
    </div>
  )
}

const isWorking = ({ status }: Delegation) => status === 'queued' || status === 'running'

function StepRow({ delegation, team }: { delegation: Delegation; team: Team }) {
  const agent = team.agents.find((a) => a.id === delegation.agent_id)
  const state = isWorking(delegation) ? 'Working' : delegation.status === 'succeeded' ? 'Done' : 'Failed'
  const chat = { kind: 'chat' as const, id: delegation.agent_id, thread: delegation.thread_id }
  return (
    <div className="pv-delegation-step" data-state={state}>
      {agent ? <Avatar agent={agent} size={24} /> : <ChatCircleIcon size={20} />}
      <span className="pv-delegation-copy">
        <strong>{agent?.name ?? delegation.agent_id}</strong>
        <span className="pv-delegation-title">{delegation.title}</span>
      </span>
      <span className="pv-delegation-state">
        <WorkPlanIndicator state={state === 'Working' ? 'Running' : state === 'Done' ? 'Done' : 'Waiting'} />
        {state}
      </span>
      <Button variant="quiet" className="pv-delegation-open" onClick={() => team.open(chat, true)}>
        Open chat
      </Button>
    </div>
  )
}

/** A message from another agent's chat: the task it gives this one, or the result of a task it did.
 *  It sits on the agent's side of the chat, as it is not the owner's. */
export function TeammateMessage({ message, team }: { message: MessageRecord; team: Team }) {
  const { space } = useContext(BackendContext)
  const [whole, setWhole] = useState(false)
  const from = message.from_thread_id
  const owner = space?.threads.find((t) => t.id === from)?.agent_id
  const agent = team.agents.find((a) => a.id === owner)
  // Only a result says how the teammate's turn ended.
  const outcome = message.step_outcome
  const failed = !!outcome && outcome !== 'succeeded'
  const what = outcome ? (failed ? 'step failed' : 'result') : 'task'
  const long = message.text.length > 700 || message.text.split('\n').length > 8
  return (
    <div className="pv-content-agent-message pv-teammate" data-failed={failed || undefined}>
      {agent ? <Avatar agent={agent} size={28} /> : <ChatCircleIcon size={24} />}
      <div className="pv-content-agent-copy">
        <div className="pv-content-byline">
          {agent?.name ?? 'A teammate'} <span>· {what}</span>
        </div>
        <div className={long && !whole ? 'pv-teammate-text folded' : 'pv-teammate-text'}>
          <ChatMarkdown text={message.text} />
        </div>
        <div className="pv-teammate-actions">
          {long && (
            <Button variant="link" onClick={() => setWhole(!whole)}>
              {whole ? 'Show less' : 'Show all'}
            </Button>
          )}
          {from && agent && (
            <Button
              variant="quiet"
              className="pv-delegation-open"
              onClick={() => team.open({ kind: 'chat', id: agent.id, thread: from }, true)}
            >
              Open chat
            </Button>
          )}
        </div>
      </div>
    </div>
  )
}

/** How many teammates work for this chat now, and who. */
export function TeammatesWorking({ delegations, team }: { delegations: Delegation[]; team: Team }) {
  const working = delegations.filter(isWorking)
  if (!working.length) return null
  // One teammate can work on two tasks at once: "Vero (2)".
  const counts = new Map<string, number>()
  for (const { agent_id } of working) {
    const name = team.agents.find((a) => a.id === agent_id)?.name ?? agent_id
    counts.set(name, (counts.get(name) ?? 0) + 1)
  }
  const names = [...counts].map(([name, count]) => (count > 1 ? `${name} (${count})` : name))
  return (
    <div className="pv-teammates-working" role="status">
      <WorkPlanIndicator state="Running" />
      {working.length === 1 ? '1 teammate working' : `${working.length} teammates working`} ·{' '}
      {names.join(', ')}
    </div>
  )
}
