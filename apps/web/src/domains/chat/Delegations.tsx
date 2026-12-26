import { useContext, useState, type ReactNode } from 'react'
import { ArrowsSplitIcon, ChatCircleIcon } from '@phosphor-icons/react'
import type { Delegation, MessageRecord } from '../../api/types'
import { Avatar } from '../../shared/Avatar'
import type { Agent, Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { WorkPlanIndicator } from '../plans/WorkPlanIndicator'
import { BackendContext } from '../backend/BackendProvider'
import { MessageText } from './ChatMarkdown'

/** What a chat can name and open. */
export type Team = {
  agents: Agent[]
  open: Open
  /** Shows a turn in Logs. */
  openLog?: (runId: string) => void
}

/** The work that a turn of this chat gave to teammates: one card, one row for each. */
export function DelegationCards({ delegations, team }: { delegations: Delegation[]; team: Team }) {
  if (!delegations.length) return null
  return (
    <div className="pv-delegation" aria-label="Delegated work">
      {delegations.map((delegation) => (
        <StepRow
          key={delegation.run_id}
          team={team}
          agentId={delegation.agent_id}
          title={delegation.title}
          state={isWorking(delegation) ? 'Working' : delegation.status === 'succeeded' ? 'Done' : 'Failed'}
          threadId={delegation.thread_id}
        />
      ))}
    </div>
  )
}

const isWorking = ({ status }: Delegation) => status === 'queued' || status === 'running'

/** How a row says its work stands. */
export type StepState = 'Waiting' | 'Working' | 'Done' | 'Failed' | 'Skipped' | 'Stopped'

/** One piece of work in a card: who does it, what it is, how it stands, and the way to its chat. */
export function StepRow({
  team,
  agentId,
  name,
  title,
  state,
  threadId,
  children,
}: {
  team: Team
  /** The teammate. A step without one, such as a condition, has a `name`. */
  agentId?: string
  name?: string
  title: string
  state: StepState
  /** The chat of the work, once it has one. */
  threadId?: string
  /** What the owner can do with the step. */
  children?: ReactNode
}) {
  const agent = team.agents.find((a) => a.id === agentId)
  return (
    <div className="pv-delegation-step" data-state={state}>
      {agent ? <Avatar agent={agent} size={24} /> : agentId ? <ChatCircleIcon size={20} /> : <ArrowsSplitIcon size={20} />}
      <span className="pv-delegation-copy">
        <strong>{agent?.name ?? agentId ?? name}</strong>
        <span className="pv-delegation-title">{title}</span>
      </span>
      <span className="pv-delegation-state">
        <WorkPlanIndicator state={state === 'Working' ? 'Running' : state === 'Done' ? 'Done' : 'Waiting'} />
        {state}
      </span>
      <span className="pv-delegation-actions">
        {children}
        {agentId && threadId && (
          <Button
            variant="quiet"
            className="pv-delegation-open"
            onClick={() => team.open({ kind: 'chat', id: agentId, thread: threadId }, true)}
          >
            Open chat
          </Button>
        )}
      </span>
    </div>
  )
}

/** A message from another agent's chat: the task it gives this one, or the result of a task it did.
 *  It sits on the agent's side of the chat, as it is not the owner's. */
export function TeammateMessage({ message, team, outside }: { message: MessageRecord; team: Team; outside: boolean }) {
  const { space } = useContext(BackendContext)
  const [whole, setWhole] = useState(false)
  const from = message.from_thread_id
  const owner = space?.threads.find((t) => t.id === from)?.agent_id
  const agent = team.agents.find((a) => a.id === owner)
  // Only a result says how the teammate's turn ended.
  const outcome = message.step_outcome
  const failed = !!outcome && outcome !== 'succeeded'
  // A message that no chat sent tells how a workflow run ended.
  const what = !outcome ? 'task' : !failed ? 'result' : !from ? (outcome === 'cancelled' ? 'stopped' : 'failed') : 'step failed'
  const long = message.text.length > 700 || message.text.split('\n').length > 8
  return (
    <div className="pv-content-agent-message pv-teammate" data-failed={failed || undefined}>
      {agent ? <Avatar agent={agent} size={28} /> : from ? <ChatCircleIcon size={24} /> : <ArrowsSplitIcon size={24} />}
      <div className="pv-content-agent-copy">
        <div className="pv-content-byline">
          {agent?.name ?? (from ? 'A teammate' : 'Workflow')} <span>· {what}</span>
        </div>
        <div className={long && !whole ? 'pv-teammate-text folded' : 'pv-teammate-text'}>
          <MessageText message={message} outside={outside} author={agent?.id} open={team.open} />
        </div>
        <div className="pv-teammate-actions">
          {long && (
            <Button variant="link" aria-expanded={whole} onClick={() => setWhole(!whole)}>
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
