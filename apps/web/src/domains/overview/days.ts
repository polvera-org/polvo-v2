import type { ActivityResponse, TaskSummary, Turn } from '../../api'
import { didNotFinish, doneTasks, groupBy, spanOf, workedTime, type DoneTask, type Span } from './turns'
import { dayStart } from './words'

export const DAYS = 14
export const firstDay = (now: number) => dayStart(now, 1 - DAYS)

export type ChatWork = { agent: string; thread: string; turns: number; unfinished: number; time: number }
export type Day = {
  date: Date
  today: boolean
  /** Whether Polvo wrote down what happened to tasks on this day. */
  counted: boolean
  done: DoneTask[]
  /** How long agents worked, and how much of it was in turns that did not finish. */
  worked: number
  lost: number
  turns: number
  unfinished: number
  /** The one that worked longest is first. */
  chats: ChatWork[]
}

/** The turns that were open in a part of the time. One that ended as it started counts too. */
function openIn(turns: Turn[], now: number, [from, to]: Span) {
  return turns.filter((turn) => {
    const span = spanOf(turn, now)
    return span && span[0] < to && (span[1] > from || span[0] >= from)
  })
}

function chatWork(turns: Turn[], now: number, span: Span): ChatWork[] {
  return [...groupBy(turns, ({ thread_id }) => thread_id)]
    .map(([thread, turns]) => ({
      agent: turns[0].agent_id,
      thread,
      turns: turns.length,
      unfinished: turns.filter(didNotFinish).length,
      time: workedTime(turns, now, span),
    }))
    .sort((a, b) => b.time - a.time)
}

/** The last 14 days where the browser is, the oldest first. */
export function lastDays(activity: ActivityResponse, now: number): Day[] {
  const done = doneTasks(activity, now)
  const since = activity.counting_since ? Date.parse(activity.counting_since) : now
  return Array.from({ length: DAYS }, (_, i) => {
    const date = dayStart(now, i + 1 - DAYS)
    const span: Span = [date.getTime(), dayStart(date, 1).getTime()]
    const turns = openIn(activity.turns, now, span)
    const unfinished = turns.filter(didNotFinish)
    return {
      date,
      today: i === DAYS - 1,
      counted: span[1] > since,
      done: done.filter(({ at }) => at >= span[0] && at < span[1]),
      worked: workedTime(turns, now, span),
      lost: workedTime(unfinished, now, span),
      turns: turns.length,
      unfinished: unfinished.length,
      chats: chatWork(turns, now, span),
    }
  })
}

/** The numbers of all days together. A turn over midnight is one turn. */
export function totals(days: Day[], activity: ActivityResponse, now: number) {
  const turns = openIn(activity.turns, now, [days[0].date.getTime(), dayStart(now, 1).getTime()])
  const done = days.flatMap(({ done }) => done)
  return {
    done: done.length,
    byOwner: done.filter(({ actor }) => actor === 'owner').length,
    worked: days.reduce((sum, { worked }) => sum + worked, 0),
    turns: turns.length,
    unfinished: turns.filter(didNotFinish).length,
  }
}

/** Whether there is nothing to draw: no task was ever done, and no agent worked in these days. */
export function isQuiet(activity: ActivityResponse, tasks: TaskSummary[], now: number) {
  const { done, turns } = totals(lastDays(activity, now), activity, now)
  return !done && !turns && !tasks.some(({ status }) => status === 'done')
}
