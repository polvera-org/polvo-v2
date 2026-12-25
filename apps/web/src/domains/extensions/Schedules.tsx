import { useEffect, useRef, useState, type ReactNode } from 'react'
import { DotsThreeIcon, PencilSimpleIcon, PlusIcon, TrashIcon } from '@phosphor-icons/react'
import {
  addSchedule,
  changeSchedule,
  DAYS,
  removeSchedule,
  type ExtensionInfo,
  type Schedule,
  type ScheduleTime,
} from '../../api'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import { Menu } from '../../ui/Menu'
import { useNow } from '../overview/useNow'
import { ConfirmRemoval } from './ConfirmRemoval'
import { eventDraftOf, keepEventDraft } from './drafts'
import { NotYet } from './notYet'
import { ScheduleForm } from './ScheduleForm'
import {
  browserZone,
  changedIn,
  daysText,
  formOf,
  nextTime,
  sameTime,
  timeOfSchedule,
  zoneText,
} from './scheduleWords'
import type { Followed, Rules } from './useEventRules'
import './schedules.css'

/** What a schedule adds to the card of its event. */
export type ScheduleParts = { schedule: string; details: ReactNode; menu: ReactNode; children: ReactNode }

/** The draft of a schedule to add; the others have the id of theirs. */
const NEW = 'new'
const newTime = (): ScheduleTime => ({ days: [...DAYS], at: '08:00', zone: browserZone() })

/** The schedules of the space. Each is an event, so `card` shows it with the workflows that are on for it. */
export function Schedules({
  spaceId,
  extensionId,
  schedules,
  rules,
  card,
  children,
}: {
  spaceId: string
  extensionId: string
  schedules: Followed<Schedule[]>
  rules: Rules
  card: (event: ExtensionInfo['events'][number], parts: ScheduleParts) => ReactNode
  /** What the owner should know before they add one. */
  children: ReactNode
}) {
  const now = useNow()
  const { saved, error, busy, load, change } = schedules
  const [drafts, setDrafts] = useState(() => eventDraftOf(spaceId, extensionId).schedules ?? {})
  const [removing, setRemoving] = useState<Schedule>()
  const heading = useRef<HTMLHeadingElement>(null)
  const cards = useRef<HTMLDivElement>(null)
  const adder = useRef<HTMLButtonElement>(null)
  // The form that the owner just opened takes the focus. One that was open when the page came does not.
  const opened = useRef<string>(undefined)

  const setDraft = (key: string, draft: Partial<ScheduleTime> | undefined) => {
    // What is kept, not `drafts`: a save can end long after this was drawn.
    const { [key]: _, ...others } = eventDraftOf(spaceId, extensionId).schedules ?? {}
    const next = draft ? { ...others, [key]: draft } : others
    setDrafts(next)
    keepEventDraft(spaceId, extensionId, { schedules: next })
  }
  const begin = (key: string) => {
    opened.current = key
    setDraft(key, drafts[key] ?? {})
  }
  const menuOf = (id: number) => cards.current?.querySelector<HTMLElement>(`[data-schedule="${id}"]`)

  /** Nothing was sent: the focus goes back to where the form came from. */
  const close = (id: number) => {
    setDraft(`${id}`, undefined)
    menuOf(id)?.focus()
  }

  const add = async (time: ScheduleTime) => {
    const failed = await change(
      () => addSchedule(spaceId, time),
      () => cards.current?.lastElementChild?.querySelector('button'),
    )
    if (!failed) setDraft(NEW, undefined)
    return failed
  }
  const save = async (schedule: Schedule, time: ScheduleTime) => {
    const { id } = schedule
    if (sameTime(schedule, time)) {
      close(id)
      return
    }
    const failed = await change(
      () => changeSchedule(spaceId, id, time),
      () => menuOf(id),
    )
    if (!failed) setDraft(`${id}`, undefined)
    return failed
  }
  const remove = async ({ id }: Schedule) => {
    const failed = await change(
      async () => {
        const left = await removeSchedule(spaceId, id)
        setDraft(`${id}`, undefined)
        // Its workflows are off now. Without this the page would show them once more, for an event that is gone.
        await rules.load()
        return left
      },
      () => heading.current,
    )
    if (failed) throw failed
  }

  // Removed somewhere else while the owner changed it here.
  const gone = Object.keys(drafts).filter((key) => key !== NEW && !saved?.some(({ id }) => `${id}` === key))
  const ids = [...(saved ?? []).map(({ id }) => id), ...gone.map(Number)].sort((a, b) => a - b)

  return (
    <section className="stack pref-group">
      <h3 ref={heading} tabIndex={-1}>
        Schedules
      </h3>
      <p>A schedule is a time that starts work here, such as every morning. Add one, then turn a workflow on for it.</p>
      {children}
      {!saved && error && (
        <div className="extension-failed" role="alert">
          <p>
            <b>The schedules did not load.</b> {error}
          </p>
          <Button variant="quiet" onClick={() => void load()}>
            Try again
          </Button>
        </div>
      )}
      {!saved && !error && (
        <div className="bones stack" aria-hidden>
          <div className="event">
            <span className="pref-copy">
              <Bone width={170} at={0.1} />
              <Bone width={130} at={0.2} />
            </span>
          </div>
        </div>
      )}
      {saved && ids.length > 0 && (
        <div className="stack" ref={cards}>
          {ids.map((id) => {
            const key = `${id}`
            const schedule = saved.find((one) => one.id === id)
            if (!schedule)
              return (
                <Gone
                  key={key}
                  draft={drafts[key]}
                  dismiss={() => {
                    setDraft(key, undefined)
                    heading.current?.focus()
                  }}
                />
              )
            const name = timeOfSchedule(schedule)
            return card(
              { name: schedule.event, description: name },
              {
                schedule: name,
                details: (
                  <>
                    <small>Time zone: {zoneText(schedule.zone)}</small>
                    {!schedule.problem && <NextTime schedule={schedule} now={now} />}
                  </>
                ),
                menu: (
                  <Menu
                    label={`Change or remove: ${name}`}
                    data-schedule={schedule.id}
                    items={[
                      {
                        name: 'Change',
                        icon: <PencilSimpleIcon />,
                        run: () => begin(key),
                      },
                      { name: 'Remove', icon: <TrashIcon />, run: () => setRemoving(schedule) },
                    ]}
                  >
                    <DotsThreeIcon weight="bold" />
                  </Menu>
                ),
                children: (
                  <>
                    {schedule.problem && (
                      <p className="extension-error" role="status">
                        <b>This schedule cannot start:</b> {schedule.problem}
                      </p>
                    )}
                    {drafts[key] && (
                      <div className="event-panel">
                        <ScheduleForm
                          time={formOf(schedule, drafts[key])}
                          type={(time) => setDraft(key, changedIn(time, schedule))}
                          action="Save"
                          busy={busy}
                          focus={opened.current === key}
                          save={(time) => save(schedule, time)}
                          cancel={() => close(schedule.id)}
                        />
                      </div>
                    )}
                  </>
                ),
              },
            )
          })}
        </div>
      )}
      {saved && drafts[NEW] && (
        <div className="event" role="group" aria-label="New schedule">
          <ScheduleForm
            time={formOf(newTime(), drafts[NEW])}
            type={(time) => setDraft(NEW, changedIn(time, newTime()))}
            action="Add schedule"
            busy={busy}
            focus={opened.current === NEW}
            save={add}
            cancel={() => {
              setDraft(NEW, undefined)
              opened.current = undefined
              requestAnimationFrame(() => adder.current?.focus())
            }}
          />
        </div>
      )}
      {saved && !drafts[NEW] && (
        <div>
          <Button
            ref={adder}
            variant={saved.length ? 'quiet' : 'primary'}
            onClick={() => begin(NEW)}
          >
            <PlusIcon />
            Add a schedule
          </Button>
        </div>
      )}
      {removing && (
        <ConfirmRemoval
          title="Remove this schedule?"
          action="Remove schedule"
          remove={() => remove(removing)}
          close={() => setRemoving(undefined)}
        >
          {timeOfSchedule(removing)}, {zoneText(removing.zone)}. Its workflows are turned off with it. Their files stay.
        </ConfirmRemoval>
      )}
    </section>
  )
}

/** In place of the card of a schedule that is gone: what was chosen for it is not lost without a word. */
function Gone({ draft: { days, at, zone }, dismiss }: { draft: Partial<ScheduleTime>; dismiss: () => void }) {
  const button = useRef<HTMLButtonElement>(null)
  // The card took the focus with it when the owner was in it.
  useEffect(() => {
    if (document.activeElement === document.body) button.current?.focus({ preventScroll: true })
  }, [])
  const chosen = [days?.length && daysText(days), at, zone && zoneText(zone)].filter(Boolean).join(', ')
  return (
    <div className="event">
      <div className="event-head">
        <span className="pref-copy" role="alert">
          <strong>This schedule was removed</strong>
          <small>
            Someone removed it in another window{chosen && `, so what you changed here was not saved: ${chosen}`}.
          </small>
        </span>
        <Button ref={button} variant="quiet" onClick={dismiss}>
          Dismiss
        </Button>
      </div>
    </div>
  )
}

function NextTime({ schedule: { next_at, zone }, now }: { schedule: Schedule; now: number }) {
  const at = Date.parse(next_at)
  const { yours, theirs } = nextTime(at, now, zone)
  return (
    <small>
      <NotYet /> {at > now ? 'Next time' : 'Was due'}:{' '}
      <time dateTime={next_at}>{theirs ? `${theirs} there, ${yours} where you are` : yours}</time>
    </small>
  )
}
