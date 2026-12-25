import { useEffect, useRef, useState, type CSSProperties, type KeyboardEvent } from 'react'
import type { ActivityResponse, TaskSummary } from '../../api'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'
import { lastDays, totals, type Day } from './days'
import type { ChatInfo } from '../chat/chatInfo'
import { Dot } from './OverviewRow'
import { PickedDay } from './PickedDay'
import { capital, count, dayAndMonth, duration, shortDuration, weekday } from './words'

const HOUR = 3_600_000
const keyOf = ({ date }: Day) => date.getTime()

/** What a screen reader says of a day. */
function describe(day: Day) {
  const tasks = day.counted ? `${count(day.done.length, 'task')} done` : 'tasks not counted yet'
  const work = day.worked ? `${duration(day.worked)} of agent work` : day.turns ? '' : 'no agent work'
  const lost = day.unfinished ? `${count(day.unfinished, 'turn')} did not finish` : ''
  return `${weekday(day.date)} ${dayAndMonth(day.date)}: ${[tasks, work, lost].filter(Boolean).join(', ')}`
}

/** A bar as high as `value` is in `top`, under the room that the number above it takes. */
const height = (value: number, top: number): CSSProperties => ({
  height: `max(2px, calc((100% - 1.125rem) * ${value / top}))`,
})

/** The tasks that were done and the time that agents worked on each of the last 14 days. */
export function LastDays({
  activity,
  tasks,
  quiet,
  agents,
  main,
  now,
  chatOf,
  openChat,
  openTask,
}: {
  activity: ActivityResponse
  tasks: TaskSummary[]
  /** Nothing happened yet, so there is no chart. */
  quiet: boolean
  agents: Agent[]
  /** The name of the main agent. */
  main: string
  now: number
  chatOf: (thread?: string) => ChatInfo
  openChat: (agent: string, thread?: string) => void
  openTask: (id: string) => void
}) {
  const [pickedKey, pick] = useState<number | null>(null)
  const chart = useRef<HTMLDivElement>(null)
  const days = lastDays(activity, now)
  const sum = totals(days, activity, now)
  const picked = days.find((day) => keyOf(day) === pickedKey)
  const canPick = (day: Day) => day.counted || day.turns > 0

  const focusDay = (day: Day) => chart.current?.querySelector<HTMLElement>(`[data-day="${keyOf(day)}"]`)?.focus()
  const goBack = () => {
    if (picked) focusDay(picked)
    pick(null)
  }
  useEffect(() => {
    if (!picked) return
    const key = (event: globalThis.KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || document.querySelector('dialog[open]')) return
      goBack()
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  })

  const move = (event: KeyboardEvent, day: Day) => {
    const others = days.filter(canPick)
    const at = others.indexOf(day)
    const next = {
      ArrowLeft: others[at - 1],
      ArrowRight: others[at + 1],
      Home: others[0],
      End: others.at(-1),
    }[event.key]
    if (!next) return
    event.preventDefault()
    focusDay(next)
  }

  const everDone = sum.done > 0 || tasks.some(({ status }) => status === 'done')
  const top = {
    done: Math.max(3, ...days.map(({ done }) => done.length)),
    worked: Math.max(HOUR, ...days.map(({ worked }) => worked)),
  }
  // The highest bar says its number, and so does the picked day.
  const highest = {
    done: days.find(({ done }) => done.length && done.length === Math.max(...days.map(({ done }) => done.length))),
    worked: days.find(({ worked }) => worked && worked === Math.max(...days.map(({ worked }) => worked))),
  }
  const captions = {
    done: everDone ? (
      <>
        <b>{count(sum.done, 'task')} done</b>
        {sum.done > 0 && (
          <span>
            {sum.done - sum.byOwner} by agents, {sum.byOwner} by you
          </span>
        )}
      </>
    ) : (
      <>
        <b>No task done yet</b>
        <span>What you and {main} finish shows here.</span>
      </>
    ),
    worked: sum.turns ? (
      <>
        <b>{capital(duration(sum.worked))} of agent work</b>
        <span>
          {count(sum.turns, 'turn')}
          {sum.unfinished > 0 && (
            <>
              <Dot />
              <i className="overview-key" />
              {sum.unfinished} did not finish
            </>
          )}
        </span>
      </>
    ) : (
      <span>No agent has worked in the last 14 days.</span>
    ),
  }

  const uncounted = days.filter(({ counted }) => !counted)
  const start = activity.counting_since ? new Date(activity.counting_since) : new Date(now)
  const startText = `${days.at(-1)!.date <= start ? 'today, ' : ''}${dayAndMonth(start)}`
  const note = uncounted.length > 0 && (
    <p className="overview-note">
      Counting {uncounted.some(({ turns }) => turns) && 'tasks '}since {startText}. The days before are left open, not
      counted as zero.
    </p>
  )

  if (quiet)
    return (
      <section aria-labelledby="overview-days">
        <h2 id="overview-days">Last 14 days</h2>
        <p className="overview-caption">{captions.done}</p>
        <p className="overview-caption">{captions.worked}</p>
      </section>
    )
  const stop = picked ?? days.at(-1)!
  return (
    <section aria-labelledby="overview-days" data-unfolded={!!picked}>
      <h2 id="overview-days">Last 14 days</h2>
      <div
        ref={chart}
        className="overview-chart"
        data-picked={!!picked}
        data-done={everDone}
        data-worked={sum.turns > 0}
        role="group"
        aria-label="Tasks done and agent work, by day"
      >
        <p className="overview-caption">{captions.done}</p>
        <p className="overview-caption">{captions.worked}</p>
        {days.map((day) => {
          const says = (kind: 'done' | 'worked') => day === picked || (!picked && day === highest[kind])
          return (
            <Button
              key={keyOf(day)}
              className="overview-day"
              data-day={keyOf(day)}
              data-today={day.today}
              data-counted={day.counted}
              aria-pressed={day === picked}
              aria-label={describe(day)}
              tabIndex={day === stop ? 0 : -1}
              disabled={!canPick(day)}
              onClick={() => pick(day === picked ? null : keyOf(day))}
              onKeyDown={(event) => move(event, day)}
            >
              <span className="overview-band">
                {day.done.length > 0 && says('done') && <span className="overview-value">{day.done.length}</span>}
                {day.done.length > 0 && <i data-bar="done" style={height(day.done.length, top.done)} />}
              </span>
              <span className="overview-band">
                {day.worked > 0 && says('worked') && (
                  <span className="overview-value">{shortDuration(day.worked)}</span>
                )}
                {day.lost > 0 && <i data-bar="lost" style={height(day.lost, top.worked)} />}
                {day.worked > day.lost && <i data-bar="worked" style={height(day.worked - day.lost, top.worked)} />}
              </span>
              <span className="overview-axis">
                <span>{weekday(day.date)[0]}</span>
                <span className="overview-date">{day.date.getDate()}</span>
              </span>
            </Button>
          )
        })}
      </div>
      {picked ? (
        <PickedDay
          day={picked}
          tasks={tasks}
          agents={agents}
          chatOf={chatOf}
          openChat={openChat}
          openTask={openTask}
          close={goBack}
        />
      ) : (
        <>
          <p className="overview-hint">Pick a day to see what was done and who worked on it.</p>
          {note}
        </>
      )}
    </section>
  )
}
