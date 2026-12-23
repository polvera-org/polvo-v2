import { useContext, useMemo } from 'react'
import { listTasks, useSpaceData, type SpaceUsageSummaryResponse, type ThreadInfo } from '../../api'
import type { Agent } from '../../shared/model'
import { BackendContext } from '../backend/BackendProvider'
import { useListedThreads } from '../backend/useListedThreads'
import type { Account } from '../credentials/Models'
import { agentRows } from './agentRows'
import { AgentsNow } from './AgentsNow'
import { LastDays } from './LastDays'
import { MonthSpend } from './MonthSpend'
import { needsOwner } from './needs'
import { NeedsYou } from './NeedsYou'
import { monthSpend } from './spend'
import { useActivity } from './useActivity'
import { useNow } from './useNow'
import { monthName } from './words'
import './overview.css'

/** A chat as the page names it, and the thread that opens it. Only a chat that nothing names is the main one. */
export type ChatInfo = { title: string; thread?: string }

const TASK_CHANGES = ['files.changed', 'tasks.changed']

function NotLoaded({ what }: { what: string }) {
  return (
    <p className="overview-failed" role="alert">
      <b>{what} did not load.</b> Reload the page to try again.
    </p>
  )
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
  /** Null when they did not load: then no total is true. */
  accounts: Account[] | null
  usage: SpaceUsageSummaryResponse | null
  usageFailed: boolean
  openChat: (agent: string, thread?: string) => void
  openTask: (id: string) => void
  openTasks: () => void
  /** Opens the editor of a provider in Settings, or the list of them. */
  openAccount: (provider?: string) => void
}) {
  const { proposals, space: current } = useContext(BackendContext)
  const { activity, activityFailed } = useActivity(spaceId)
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

  const loading =
    (!activity && !activityFailed) || (!tasks && !tasksFailed) || (!usage && !usageFailed)
  if (loading)
    return (
      <main className="overview">
        <p className="overview-loading" role="status">
          Loading the Overview…
        </p>
      </main>
    )
  const month = usage && monthName(usage.month_start)
  return (
    <main className="overview">
      <h1 className="overview-hidden">Overview of {space}</h1>
      <div className="overview-page">
        {activity && tasks ? (
          <NeedsYou needs={needsOwner({ activity, tasks, proposals, agents }, now)} agents={agents} {...links} />
        ) : (
          <NotLoaded what="What waits for you" />
        )}
        {usage && tasks ? (
          <AgentsNow
            rows={agentRows(agents, usage, tasks, activity)}
            tasks={tasks}
            openTasks={openTasks}
            {...links}
          />
        ) : (
          <NotLoaded what="The agents and tasks" />
        )}
        {activity && tasks ? (
          <LastDays activity={activity} tasks={tasks} agents={agents} main={(agents.find(({ id }) => id === 'polvo') ?? agents[0]).name} {...links} />
        ) : (
          <NotLoaded what="The last 14 days" />
        )}
        {usage && month && accounts ? (
          <MonthSpend
            spend={monthSpend(accounts, spaceId, usage)}
            month={month}
            now={now}
            openAccount={openAccount}
          />
        ) : (
          <NotLoaded what="The costs" />
        )}
      </div>
    </main>
  )
}
