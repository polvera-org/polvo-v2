import { useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { listTasks, useSpaceData, type SpaceUsageSummaryResponse, type ThreadInfo } from '../../api'
import { useStored, type Agent } from '../../shared/model'
import { BackendContext } from '../backend/BackendProvider'
import { useListedThreads } from '../backend/useListedThreads'
import type { Account } from '../credentials/Models'
import { agentRows } from './agentRows'
import { AgentsNow } from './AgentsNow'
import { LastDays } from './LastDays'
import { MonthSpend } from './MonthSpend'
import { needsOwner } from './needs'
import { FIRST, NeedsYou } from './NeedsYou'
import { AgentsBones, DaysBones, MonthBones, NeedsBones } from './OverviewBones'
import { monthSpend } from './spend'
import { useActivity } from './useActivity'
import { useNow } from './useNow'
import { monthName } from './words'
import './overview.css'

/** A chat as the page names it, and the thread that opens it. Only a chat that nothing names is the main one. */
export type ChatInfo = { title: string; thread?: string }

const TASK_CHANGES = ['files.changed', 'tasks.changed']

/**
 * One section of the page, which waits for nothing but its own answers: its bones until they are there,
 * and words when one of them did not come. What comes after bones is told to arrive, until it has.
 */
function Part({
  what,
  failed,
  bones,
  children,
}: {
  what: string
  failed: boolean
  bones: ReactNode
  /** The section, once all it needs is there. */
  children: ReactNode
}) {
  const waited = useRef(false)
  const [arrived, setArrived] = useState(false)
  if (children)
    return (
      <div className="overview-part" data-arrives={waited.current && !arrived} onAnimationEnd={() => setArrived(true)}>
        {children}
      </div>
    )
  if (failed)
    return (
      <p className="overview-failed" role="alert">
        <b>{what} did not load.</b> Reload the page to try again.
      </p>
    )
  waited.current = true
  return bones
}

/** What waits for the owner, what the agents do, the last 14 days, and what the month costs. */
export function Overview({
  spaceId,
  space,
  agents,
  accounts,
  usage,
  usageFailed,
  openChat,
  openTask,
  openTasks,
  openAccount,
}: {
  spaceId: string
  /** Its name. */
  space: string
  agents: Agent[]
  /** Null when they did not load: then no total is true. The app opens only when it knows. */
  accounts: Account[] | null
  usage: SpaceUsageSummaryResponse | null
  usageFailed: boolean
  openChat: (agent: string, thread?: string) => void
  openTask: (id: string) => void
  openTasks: () => void
  /** Opens the editor of a provider in Settings, or the list of them. */
  openAccount: (provider?: string) => void
}) {
  const { proposals, proposalsLoading, proposalsFailed, space: current } = useContext(BackendContext)
  const { activity, activityFailed, dismiss } = useActivity(spaceId)
  const [tasks, , tasksFailed] = useSpaceData(spaceId, TASK_CHANGES, listTasks)
  const now = useNow()
  const named = useMemo(
    () => [
      ...(activity?.turns ?? []).map(({ thread_id }) => thread_id),
      ...[...(usage?.active_agents ?? []), ...(usage?.waiting_agents ?? [])].map(({ thread_id }) => thread_id),
      ...proposals.map(({ thread_id }) => thread_id),
    ],
    [activity, usage, proposals],
  )
  useListedThreads(named)
  const chatOf = (id?: string): ChatInfo => {
    const thread = current?.threads.find((thread) => thread.id === id)
    // Until the list has it, the chat still opens by its own id.
    if (!thread) return { title: 'Chat', thread: id }
    // Another chat may have this title too, and the first one is the main chat.
    const isMain = (other: ThreadInfo) => other.title === 'Main' && other.agent_id === thread.agent_id
    return current?.threads.find(isMain) === thread
      ? { title: 'Main chat', thread: 'main' }
      : { title: thread.title, thread: thread.id }
  }
  const links = { now, chatOf, openChat, openTask }

  const needs =
    activity && tasks && !proposalsLoading && !proposalsFailed
      ? needsOwner({ activity, tasks, proposals, agents }, now)
      : null
  // The bones of the next visit take the room of the rows of this one, so that the page below stays where it is.
  const [rows, setRows] = useStored('overview-needs-rows', 0)
  const shown = needs ? Math.min(needs.length, FIRST) : rows
  useEffect(() => {
    if (shown !== rows) setRows(shown)
  }, [rows, setRows, shown])

  const loading =
    (!activity && !activityFailed) || (!tasks && !tasksFailed) || (!usage && !usageFailed) || proposalsLoading
  const month = usage && monthName(usage.month_start)
  return (
    <main className="overview">
      <h1 className="overview-hidden">Overview of {space}</h1>
      <p className="overview-hidden" role="status">
        {loading && 'Loading the Overview…'}
      </p>
      <div className="overview-page">
        <Part
          what="What waits for you"
          failed={activityFailed || tasksFailed || proposalsFailed}
          bones={<NeedsBones rows={rows} />}
        >
          {needs && <NeedsYou needs={needs} agents={agents} dismiss={dismiss} {...links} />}
        </Part>
        <Part
          what="The agents and tasks"
          failed={usageFailed || tasksFailed}
          bones={<AgentsBones agents={agents.length} />}
        >
          {usage && tasks && (
            <AgentsNow
              rows={agentRows(agents, usage, tasks, activity)}
              tasks={tasks}
              openTasks={openTasks}
              {...links}
            />
          )}
        </Part>
        <Part what="The last 14 days" failed={activityFailed || tasksFailed} bones={<DaysBones now={now} />}>
          {activity && tasks && (
            <LastDays
              activity={activity}
              tasks={tasks}
              agents={agents}
              main={(agents.find(({ id }) => id === 'polvo') ?? agents[0]).name}
              {...links}
            />
          )}
        </Part>
        <Part what="The costs" failed={usageFailed || !accounts} bones={<MonthBones now={now} />}>
          {usage && month && accounts && (
            <MonthSpend
              spend={monthSpend(accounts, spaceId, usage)}
              month={month}
              now={now}
              openAccount={openAccount}
            />
          )}
        </Part>
      </div>
    </main>
  )
}
