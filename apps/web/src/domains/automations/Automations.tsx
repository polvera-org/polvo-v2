import { useCallback, useEffect, useRef, useState } from 'react'
import { listExtensions, listSchedules, type EventRules, type ExtensionInfo, type Schedule } from '../../api'
import type { Agent, Doc } from '../../shared/model'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import { NoWorkflow, useEventCards } from '../extensions/EventWorkflows'
import { useEventRules, useFollowed } from '../extensions/useEventRules'
import { When } from '../extensions/When'
import { Schedules } from './Schedules'
import { timeOfSchedule } from './scheduleWords'
import '../extensions/extensions.css'
import '../extensions/events.css'
import './automations.css'

/** The built-in extension. The server keeps what starts a workflow here as its events; the owner never sees that. */
const BUILT_IN = 'polvo'
const TASK_DONE = { name: 'polvo.task-done', description: 'When a task is done' }

/** What starts a workflow by itself: a time, or a task that is done. */
export function Automations({ spaceId, agents, files }: { spaceId: string; agents: Agent[]; files: Doc[] }) {
  const events = useEventRules(spaceId, BUILT_IN)
  const { rules } = events
  const schedules = useFollowed(spaceId, 'schedules', useCallback(() => listSchedules(spaceId), [spaceId]))
  // Only for the names of those that a workflow uses: without the list their ids show.
  const [extensions, setExtensions] = useState<ExtensionInfo[]>([])
  useEffect(() => {
    listExtensions(spaceId).then(
      ({ extensions }) => setExtensions(extensions),
      () => {},
    )
  }, [spaceId])
  const { card, workflows } = useEventCards({ spaceId, extensionId: BUILT_IN, extensions, agents, files, events })
  const ready = rules && schedules.saved
  const error = (!rules && events.error) || (!schedules.saved && schedules.error)

  // The button that loads again is gone once that worked: the focus goes on from the title.
  const title = useRef<HTMLHeadingElement>(null)
  const retried = useRef(false)
  useEffect(() => {
    if (!ready || !retried.current) return
    retried.current = false
    if (document.activeElement === document.body) title.current?.focus()
  }, [ready])

  return (
    <main className="automations prefs-scroll">
      <div className="prefs">
        <h1 ref={title} tabIndex={-1}>
          Automations
        </h1>
        <p>An automation starts a workflow by itself: at a time you choose, or when a task is done.</p>
        {!ready && error && (
          <div className="extension-failed" role="alert">
            <p>
              <b>The automations did not load.</b> {error}
            </p>
            <Button
              variant="quiet"
              onClick={() => {
                retried.current = true
                void events.load()
                void schedules.load()
              }}
            >
              Try again
            </Button>
          </div>
        )}
        {!ready && !error && <Loading />}
        {ready && (
          <>
            <Status rules={rules} schedules={schedules.saved ?? []} />
            {!workflows.length && <NoWorkflow />}
            <Schedules spaceId={spaceId} extensionId={BUILT_IN} schedules={schedules} card={card} />
            <section className="stack pref-group">
              <h3 tabIndex={-1}>Tasks</h3>
              <p>Work can also start each time a task of this space moves to done. Turn a workflow on for it.</p>
              {card(TASK_DONE, { automation: { kind: 'task', by: 'Each task that is done' } })}
            </section>
          </>
        )}
      </div>
    </main>
  )
}

/** What is wrong, if anything, and when something last came. It is about schedules and tasks alike. */
function Status({ rules, schedules }: { rules: EventRules; schedules: Schedule[] }) {
  /** The server names what started a workflow as its event. The owner reads what the page calls it. */
  const inWords = (error: string) =>
    error.replace(/polvo\.(?:task-done|schedule-\d+)/g, (event) => {
      if (event === TASK_DONE.name) return `“${TASK_DONE.description}”`
      const schedule = schedules.find((one) => one.event === event)
      return schedule ? `“${timeOfSchedule(schedule)}”` : 'a schedule that was removed'
    })
  return (
    <div className="stack automations-status">
      {rules.paused_until && (
        <p className="extension-error" role="status">
          <b>
            Automations are paused until <When at={rules.paused_until} />.
          </b>{' '}
          They started too many workflows within an hour. A time that comes, or a task that is done, starts nothing
          until then.
        </p>
      )}
      {rules.waiting_error && (
        <p className="extension-error" role="status">
          <b>A workflow could not start. Polvo tries it again every minute.</b> {inWords(rules.waiting_error)}
        </p>
      )}
      {rules.last_error && (
        <p className="extension-error" role="status">
          <b>Last error:</b> {inWords(rules.last_error)}
        </p>
      )}
      {rules.last_event_at && (
        <p>
          Last scheduled time or finished task: <When at={rules.last_event_at} />
        </p>
      )}
    </div>
  )
}

function Loading() {
  return (
    <div className="bones" aria-hidden>
      {[1, 2].map((cards) => (
        <div className="stack pref-group" key={cards}>
          <Bone width={96} height={16} at={0.05} />
          <Bone width="70%" at={0.1} />
          <div className="event">
            <span className="pref-copy">
              <Bone width={170} at={0.15} />
              <Bone width={110} at={0.2} />
            </span>
          </div>
        </div>
      ))}
    </div>
  )
}
