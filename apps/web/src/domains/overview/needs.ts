import type { ActivityResponse, ProposalRecord, TaskSummary, Turn } from '../../api'
import type { Agent } from '../../shared/model'
import { groupProposals } from '../proposals/proposalGroups'
import { assignedAgent } from '../tasks/TaskAssignee'
import { DAYS, firstDay } from './days'
import { didNotFinish } from './turns'
import { dayName } from './words'

const DAY = 86_400_000
/** From when a task that does not move is shown. */
export const STUCK_DAYS = 3

export type Need = { key: string; at: number } & (
  | { kind: 'stopped'; agent: string; thread: string; why: string }
  | { kind: 'proposal'; agent: string; thread?: string; what: string }
  | { kind: 'task'; task: string; title: string; state: string; why?: string }
)

export function whyStopped(turn: Turn, agent: string) {
  if (turn.outcome === 'sandbox_lost') return 'It could not use its sandbox. Check that Docker is running, then reply.'
  if (turn.outcome === 'interrupted') return `Polvo restarted while ${agent} was working. Reply to carry on.`
  if (turn.limit_reached) return 'Limit reached. Reply to carry on.'
  const text = turn.error_message?.replace(/\s+/g, ' ').trim()
  if (!text) return 'It did not say why. Reply to carry on.'
  return text.length > 120 ? `${text.slice(0, 119).trimEnd()}…` : text
}

/** What a proposal is about, from its files. */
function whatChanges(proposals: ProposalRecord[]) {
  const names = new Set(proposals.flatMap(({ files }) => files.map(({ path }) => path.split('/').at(-1))))
  if (names.size === 1 && names.has('SOUL.md')) return 'its instructions'
  return names.size === 1 && names.has('agent.yaml') ? 'its settings' : 'its files'
}

/** What waits for the owner, the newest first. */
export function needsOwner(
  {
    activity,
    tasks,
    proposals,
    agents,
  }: { activity: ActivityResponse; tasks: TaskSummary[]; proposals: ProposalRecord[]; agents: Agent[] },
  now: number,
): Need[] {
  const nameOf = (id: string) => agents.find((agent) => agent.id === id)?.name ?? id
  // The turns are in order, so the last one of each chat stays.
  const lastTurns = new Map(activity.turns.map((turn) => [turn.thread_id, turn]))
  const waits = (turn: Turn) => didNotFinish(turn) && !turn.handled
  const stopped = [...lastTurns.values()].filter(waits).map((turn): Need => ({
    kind: 'stopped',
    key: turn.run_id,
    at: Date.parse(turn.ended_at ?? turn.started_at ?? '') || now,
    agent: turn.agent_id,
    thread: turn.thread_id,
    why: whyStopped(turn, nameOf(turn.agent_id)),
  }))
  const waiting = groupProposals(proposals.filter(({ state }) => state === 'pending')).map(
    ({ groupId, proposals }): Need => ({
      kind: 'proposal',
      key: groupId,
      at: Date.parse(proposals[0].created_at),
      agent: proposals[0].agent_id,
      thread: proposals[0].thread_id,
      what: whatChanges(proposals),
    }),
  )
  const stuck = tasks.flatMap((task) => stuckTask(task, activity, agents, lastTurns, now) ?? [])
  return [...stopped, ...waiting, ...stuck].sort((a, b) => b.at - a.at)
}

function stuckTask(
  task: TaskSummary,
  activity: ActivityResponse,
  agents: Agent[],
  lastTurns: Map<string, Turn>,
  now: number,
): Need | null {
  const row = { kind: 'task', key: `task/${task.id}`, task: task.id, title: task.title } as const
  const touched = Date.parse(task.updated_at)
  const days = (since: number) => Math.floor((now - since) / DAY)
  if (task.status === 'todo') {
    const agent = assignedAgent(agents, task.assignee)
    // Giving it to someone changes its file, so it waits since then at the latest.
    if (!agent || days(touched) < STUCK_DAYS) return null
    return { ...row, at: touched, state: `assigned to ${agent.name}, not started for ${days(touched)} days` }
  }
  const change = activity.task_changes.filter(({ task_id }) => task_id === task.id).at(-1)
  if (task.status !== 'doing' || change?.status !== 'doing') return null
  const inChats = task.chats?.map(({ thread_id }) => lastTurns.get(thread_id)).filter((turn) => !!turn) ?? []
  if (inChats.some(({ outcome }) => !outcome)) return null
  const entered = Date.parse(change.at)
  const endOf = (turn?: Turn) => Date.parse(turn?.ended_at ?? '') || 0
  const latest = inChats.sort((a, b) => endOf(b) - endOf(a))[0]
  // It stands still since it was taken up, or since a chat of it last worked.
  const worked = endOf(latest) > entered
  const at = worked ? endOf(latest) : entered
  if (days(at) < STUCK_DAYS) return null
  if (!worked) {
    // The chats may have worked on it before the turns that are here.
    const unsure = !!task.chats?.length && at < firstDay(now).getTime()
    const why = unsure
      ? `No chat has worked on it in the last ${DAYS} days.`
      : `Nobody has worked on it since ${dayName(at, now)}.`
    return { ...row, at, state: `in doing for ${days(at)} days`, why }
  }
  const agent = agents.find(({ id }) => id === latest.agent_id)?.name ?? latest.agent_id
  return {
    ...row,
    at,
    state: `in doing, no work on it for ${days(at)} days`,
    why: didNotFinish(latest)
      ? `${agent}’s last turn on it did not finish.`
      : `${agent} last worked on it on ${dayName(at, now)}.`,
  }
}
