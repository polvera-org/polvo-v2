import { useContext, useState } from 'react'
import { ChatCircleIcon } from '@phosphor-icons/react'
import type { PlanNodeSnapshot, PlanRunSnapshot } from '../../api/planTypes'
import type { MessageRecord } from '../../api/types'
import { Avatar } from '../../shared/Avatar'
import type { Agent, Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Progress } from '../plans/planMarkdown'
import { planPercent, viewerStateFromNode } from '../plans/planProgress'
import { usePlanRunsContext } from '../plans/PlanRunsProvider'
import { WorkPlanIndicator } from '../plans/WorkPlanIndicator'
import { BackendContext } from '../backend/BackendProvider'
import { ChatMarkdown } from './ChatMarkdown'

/** Who can be named and opened from a chat. */
export type Team = { agents: Agent[]; open: Open }

const stateWords: Record<string, string> = {
  Done: 'Done',
  Running: 'Working',
  Failed: 'Failed',
  'Needs input': 'Needs input',
  Waiting: 'Waiting',
}

/** The steps that a run of this chat gave to teammates without a `.plan` file, as one card each. */
export function DelegationCards({ runId, team }: { runId: string; team: Team }) {
  const { runs } = usePlanRunsContext()
  const given = runs.filter((run) => run.parent_run_id === runId && !run.source_path)
  return (
    <>
      {given.map((run) => (
        <DelegationCard key={run.plan_run_id} run={run} team={team} />
      ))}
    </>
  )
}

function DelegationCard({ run, team }: { run: PlanRunSnapshot; team: Team }) {
  const done = run.nodes.filter((node) => node.state === 'succeeded').length
  return (
    <div className="pv-delegation" aria-label="Delegated work">
      {run.nodes.length > 1 && (
        <div className="pv-delegation-head">
          <span>
            {done} of {run.nodes.length} done
          </span>
          <Progress value={planPercent(done, run.nodes.length)} />
        </div>
      )}
      {run.nodes.map((node) => (
        <StepRow key={node.node_id} node={node} team={team} />
      ))}
    </div>
  )
}

function StepRow({ node, team }: { node: PlanNodeSnapshot; team: Team }) {
  const agent = team.agents.find((a) => a.id === node.agent_id)
  const state = viewerStateFromNode(node)
  return (
    <div className="pv-delegation-step" data-state={state}>
      {agent ? <Avatar agent={agent} size={24} /> : <ChatCircleIcon size={20} />}
      <span className="pv-delegation-copy">
        <strong>{agent?.name ?? node.agent_id}</strong>
        <span className="pv-delegation-title">{node.title}</span>
      </span>
      <span className="pv-delegation-state">
        <WorkPlanIndicator state={state} />
        {stateWords[state]}
      </span>
      <OpenChat node={node} open={team.open} />
    </div>
  )
}

function OpenChat({ node, open }: { node?: PlanNodeSnapshot; open: Open }) {
  if (!node?.child_thread_id) return null
  const thread = node.child_thread_id
  return (
    <Button variant="quiet" className="pv-delegation-open" onClick={() => open({ kind: 'chat', id: node.agent_id, thread }, true)}>
      Open chat
    </Button>
  )
}

/** The step of a plan that ran in `threadId`, if one did. */
function stepIn(runs: PlanRunSnapshot[], threadId?: string) {
  if (!threadId) return undefined
  for (const run of runs) {
    const node = run.nodes.find((n) => n.child_thread_id === threadId)
    if (node) return node
  }
  return undefined
}

/** A message from another agent's chat: the task it gives this one, or the result of a step it did.
 *  It sits on the agent's side of the chat, as it is not the owner's. */
export function TeammateMessage({ message, team }: { message: MessageRecord; team: Team }) {
  const { runs } = usePlanRunsContext()
  const { space } = useContext(BackendContext)
  const [whole, setWhole] = useState(false)
  const from = message.from_thread_id
  const node = stepIn(runs, from)
  const owner = node?.agent_id ?? portable(space?.threads.find((t) => t.id === from)?.agent_id, space?.id)
  const agent = team.agents.find((a) => a.id === owner)
  const failed = node && (node.state === 'failed' || node.state === 'cancelled')
  const what = node ? (failed ? 'step failed' : 'result') : 'task'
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
          {node ? (
            <OpenChat node={node} open={team.open} />
          ) : (
            from &&
            agent && (
              <Button
                variant="quiet"
                className="pv-delegation-open"
                onClick={() => team.open({ kind: 'chat', id: agent.id, thread: from }, true)}
              >
                Open chat
              </Button>
            )
          )}
        </div>
      </div>
    </div>
  )
}

/** An agent id without the prefix of its space, as plans and the team name agents. */
function portable(agentId: string | undefined, spaceId: string | undefined) {
  const prefix = `${spaceId}:`
  return agentId?.startsWith(prefix) ? agentId.slice(prefix.length) : agentId
}

/** How many teammates work for this chat now, and who. */
export function TeammatesWorking({ threadId, team }: { threadId: string; team: Team }) {
  const { runs } = usePlanRunsContext()
  const working = runs
    .filter((run) => run.parent_thread_id === threadId)
    .flatMap((run) => run.nodes)
    .filter((node) => node.state === 'running')
  if (!working.length) return null
  // One teammate can work on two steps at once: "Vero (2)".
  const counts = new Map<string, number>()
  for (const node of working) {
    const name = team.agents.find((a) => a.id === node.agent_id)?.name ?? node.agent_id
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
