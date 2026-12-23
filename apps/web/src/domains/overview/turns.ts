import type { ActivityResponse, TaskChange, Turn } from '../../api'

/** Whether a turn stopped before its work was done. One that the owner stopped did what was asked. */
export const didNotFinish = ({ outcome }: Turn) =>
  outcome === 'failed' || outcome === 'sandbox_lost' || outcome === 'interrupted'

/** The items by a key, in the order they came. */
export function groupBy<T>(items: T[], keyOf: (item: T) => string) {
  const groups = new Map<string, T[]>()
  for (const item of items) {
    const group = groups.get(keyOf(item))
    if (group) group.push(item)
    else groups.set(keyOf(item), [item])
  }
  return groups
}

export type Span = [from: number, to: number]

/** When a turn was open, until `now` if it still is. A turn that never started was not. */
export function spanOf(turn: Turn, now: number): Span | null {
  if (!turn.started_at) return null
  const from = Date.parse(turn.started_at)
  return [from, Math.max(from, turn.ended_at ? Date.parse(turn.ended_at) : now)]
}

/** How long at least one of the spans was open. */
export function covered(spans: Span[]) {
  let sum = 0
  let end = -Infinity
  for (const [from, to] of [...spans].sort((a, b) => a[0] - b[0])) {
    if (to <= end) continue
    sum += to - Math.max(from, end)
    end = to
  }
  return sum
}

/** The time that agents worked. Two chats of one agent at once count once, two agents at once count twice. */
export function workedTime(turns: Turn[], now: number, [from, to]: Span) {
  const byAgent = new Map<string, Span[]>()
  for (const turn of turns) {
    const span = spanOf(turn, now)
    if (!span) continue
    const part: Span = [Math.max(span[0], from), Math.min(span[1], to)]
    if (part[1] <= part[0]) continue
    byAgent.set(turn.agent_id, [...(byAgent.get(turn.agent_id) ?? []), part])
  }
  return [...byAgent.values()].reduce((sum, spans) => sum + covered(spans), 0)
}

export type DoneTask = {
  id: string
  title: string
  at: number
  /** `owner`, the id of an agent, or `agent` when it is not known which one. */
  actor: string
  deleted: boolean
  /** The chats that did it and how long they worked on it, when that is certain. */
  work?: { chats: number; time: number }
}

/** The tasks that are done, or were when they were deleted. Each counts once, when it last became done. */
export function doneTasks({ task_changes, counting_since, turns }: ActivityResponse, now: number): DoneTask[] {
  const done: DoneTask[] = []
  const byTask = groupBy(task_changes, ({ task_id }) => task_id)
  for (const changes of byTask.values()) {
    let last: DoneTask | null = null
    let before: TaskChange | undefined
    for (const change of changes) {
      if (change.status === 'deleted' && last) done.push({ ...last, deleted: true })
      last = null
      // Where a task stood when the counting began is not something that happened then. A change
      // after that one did happen, also in the same millisecond.
      if (change.status === 'done' && (before || change.at !== counting_since))
        last = {
          id: change.task_id,
          title: change.title,
          at: Date.parse(change.at),
          actor: change.actor,
          deleted: false,
          // Where the task was taken up before the counting, it is not known when.
          work: before?.at === counting_since && before?.status === 'doing' ? undefined : workOn(change, before, turns, now),
        }
      before = change
    }
    if (last) done.push(last)
  }
  return done.sort((a, b) => b.at - a.at)
}

/** What the chats of a task did from when it was taken up until it was done. */
function workOn(done: TaskChange, before: TaskChange | undefined, turns: Turn[], now: number) {
  // Without the change before it, it is not known when the work began.
  if (!done.run_id || !before) return undefined
  const turnOf = ({ run_id }: TaskChange) => turns.find((turn) => run_id && turn.run_id === run_id)
  const first = before.status === 'doing' ? before : done
  const start = turnOf(first)?.started_at ?? first.at
  const end = turnOf(done)?.ended_at ?? new Date(now).toISOString()
  const chats = new Set([done.thread_id, first.thread_id].filter(Boolean))
  const time = workedTime(
    turns.filter(({ thread_id }) => chats.has(thread_id)),
    now,
    [Date.parse(start), Date.parse(end)],
  )
  return time ? { chats: chats.size, time } : undefined
}
