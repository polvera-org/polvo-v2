import { useContext, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { listTasks, useSpaceData, type SpaceUsageSummaryResponse } from '../../api'
import { useStored, type Agent } from '../../shared/model'
import { BackendContext } from '../backend/BackendProvider'
import { useListedThreads } from '../backend/useListedThreads'
import { chatInfo } from '../chat/chatInfo'
import type { Account } from '../credentials/Models'
import { agentRows } from './agentRows'
import { AgentsNow } from './AgentsNow'
import { isQuiet } from './days'
import { LastDays } from './LastDays'
import { MonthSpend } from './MonthSpend'
import { needsOwner } from './needs'
import { NeedsYou } from './NeedsYou'
import { AgentsBones, DaysBones, MonthBones, NeedsBones } from './OverviewBones'
import { monthSpend } from './spend'
import { useActivity } from './useActivity'
import { useNow } from './useNow'
import { monthName } from './words'
import './overview.css'

const TASK_CHANGES = ['files.changed', 'tasks.changed']

/**
 * One section of the page, which waits for nothing but its own answers: its bones until they are there,
 * and words when one of them did not come. What comes after bones is told to arrive, until it has.
 * The bones take the height that the section had the last time, so that the page below stays where it is. A
 * window of another width wraps the words elsewhere, so there that height says nothing, and neither does the
 * height of a section that had more rows than there are now.
 */
function Part({
  name,
  grows,
  what,
  failed,
  bones,
  children,
}: {
  /** Its height is stored under this. The last section has none, because nothing stands below it. */
  name?: string
  /** How many rows there are now, when the bones know it: they can be higher than the section was. */
  grows?: number
  what: string
  failed: boolean
  bones: ReactNode
  /** The section, once all it needs is there. */
  children: ReactNode
}) {
  const waited = useRef(false)
  const [arrived, setArrived] = useState(false)
  type Height = { width: number; height: number; rows?: number }
  const [last, setLast] = useStored<Height | null>(`overview-height-${name}`, null)
  const part = useRef<HTMLDivElement>(null)
  const there = !!children
  // Before the section is painted, so that the owner cannot leave before it is stored.
  useLayoutEffect(() => {
    const section = part.current?.firstElementChild
    if (!name || !there || !(section instanceof HTMLElement)) return
    const measure = () => {
      // The next visit starts with it folded.
      if (section.dataset.unfolded === 'true') return
      setLast({ width: window.innerWidth, height: section.offsetHeight, rows: grows })
    }
    measure()
    const resized = new ResizeObserver(measure)
    resized.observe(section)
    return () => resized.disconnect()
  }, [name, there, grows, setLast])
  if (children)
    return (
      <div
        key="section"
        ref={part}
        className="overview-part"
        data-arrives={waited.current && !arrived}
        onAnimationEnd={() => setArrived(true)}
      >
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
  const height =
    last?.width === window.innerWidth && !((grows ?? 0) < (last.rows ?? 0)) ? last.height : undefined
  return (
    <div key="bones" className="overview-part" style={grows === undefined ? { height } : { minHeight: height }}>
      {bones}
    </div>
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
  const chatOf = (id?: string) => chatInfo(current?.threads, id)
  const links = { now, chatOf, openChat, openTask }

  const needs =
    activity && tasks && !proposalsLoading && !proposalsFailed
      ? needsOwner({ activity, tasks, proposals, agents }, now)
      : null
  // The bones of the next visit show as many rows as this one, and the chart only when there was one. The first
  // time, a space whose chats nobody used yet has no chart.
  const [rows, setRows] = useStored('overview-needs-rows', 0)
  const waiting = needs ? needs.length : rows
  useLayoutEffect(() => {
    if (waiting !== rows) setRows(waiting)
  }, [rows, setRows, waiting])
  const unused = !!current?.threads.every(({ created_at, updated_at }) => created_at === updated_at)
  const [quiet, setQuiet] = useStored('overview-quiet', unused)
  const nothingYet = activity && tasks ? isQuiet(activity, tasks, now) : quiet
  useLayoutEffect(() => {
    if (nothingYet !== quiet) setQuiet(nothingYet)
  }, [nothingYet, quiet, setQuiet])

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
          name="needs"
          what="What waits for you"
          failed={activityFailed || tasksFailed || proposalsFailed}
          bones={<NeedsBones needs={rows} />}
        >
          {needs && <NeedsYou needs={needs} agents={agents} dismiss={dismiss} {...links} />}
        </Part>
        <Part
          name="agents"
          grows={agents.length}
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
        <Part
          name="days"
          what="The last 14 days"
          failed={activityFailed || tasksFailed}
          bones={<DaysBones now={now} quiet={nothingYet} />}
        >
          {activity && tasks && (
            <LastDays
              activity={activity}
              tasks={tasks}
              quiet={nothingYet}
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
