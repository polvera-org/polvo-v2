import { useEffect, useId, useRef, useState } from 'react'
import { DAYS, PolvoApiError, type Day, type ScheduleTime } from '../../api'
import { Button } from '../../ui/Button'
import { Field } from '../../ui/Field'
import { Input } from '../../ui/Input'
import { SearchSelect } from '../../ui/SearchSelect'
import { browserZone, currentZone, dayName, readTime, timeHint, typedTime, zoneChoices } from './scheduleWords'

/** The days, the time and the zone of a schedule. What is wrong is said at what it is about. */
export function ScheduleForm({
  time,
  type,
  action,
  busy,
  focus,
  save,
  cancel,
}: {
  /** `at` is the text in the field. `save` gets it as `HH:MM`. */
  time: ScheduleTime
  type: (time: ScheduleTime) => void
  /** What the button that saves says. */
  action: string
  busy: boolean
  /** The first control takes the focus when the form comes. */
  focus: boolean
  save: (time: ScheduleTime) => Promise<Error | undefined>
  cancel: () => void
}) {
  const [wrong, setWrong] = useState<{ at: 'days' | 'time' | 'zone' | 'form'; why: string }>()
  const days = useRef<HTMLDivElement>(null)
  const clock = useRef<HTMLInputElement>(null)
  const id = useId()
  useEffect(() => {
    if (focus) days.current?.querySelector('button')?.focus()
  }, [])
  const set = (part: Partial<ScheduleTime>) => {
    setWrong(undefined)
    type({ ...time, ...part })
  }
  const toggle = (day: Day) =>
    set({ days: DAYS.filter((one) => (one === day ? !time.days.includes(day) : time.days.includes(one))) })
  const problem = (at: NonNullable<typeof wrong>['at']) =>
    wrong?.at === at && (
      <p className="event-failure" role="alert">
        {wrong.why}
      </p>
    )
  const at = readTime(time.at)
  const mine = browserZone()

  return (
    <form
      className="stack schedule-form"
      // Nothing is typed over a running save.
      inert={busy}
      onSubmit={async (event) => {
        event.preventDefault()
        if (!time.days.length) {
          setWrong({ at: 'days', why: 'Pick at least one day.' })
          days.current?.querySelector('button')?.focus()
          return
        }
        if (!at) {
          setWrong({ at: 'time', why: timeHint(time.at) })
          clock.current?.focus()
          return
        }
        const failed = await save({ ...time, at })
        if (!failed) return
        // There is a day, and the time is one, so what the server refuses is the zone.
        const refused = failed instanceof PolvoApiError && failed.mapped.code === 'invalid_schedule'
        setWrong({ at: refused ? 'zone' : 'form', why: failed.message })
      }}
    >
      <div className="stack">
        <strong id={id}>Days</strong>
        <div className="schedule-days" role="group" aria-labelledby={id} ref={days}>
          {DAYS.map((day) => (
            <Button
              key={day}
              variant="quiet"
              aria-label={dayName(day)}
              aria-pressed={time.days.includes(day)}
              onClick={() => toggle(day)}
            >
              {dayName(day).slice(0, 3)}
            </Button>
          ))}
        </div>
        {problem('days')}
      </div>
      <div className="event-picks">
        <div className="stack">
          <Field label={<strong>Time</strong>}>
            <Input
              ref={clock}
              autoComplete="off"
              aria-describedby={`${id}-hint`}
              aria-invalid={wrong?.at === 'time'}
              value={time.at}
              onChange={(event) => set({ at: event.target.value })}
              // What was read takes the place of what was typed.
              onBlur={() => at && time.at !== typedTime(at) && set({ at: typedTime(at) })}
            />
          </Field>
          <div id={`${id}-hint`}>{problem('time') || <small role="status">{timeHint(time.at)}</small>}</div>
        </div>
        <div className="stack">
          <strong>Time zone</strong>
          <SearchSelect
            label="Choose a time zone"
            placeholder="Search a city, such as Lisbon"
            value={currentZone(time.zone)}
            options={zoneChoices(time.zone, mine)}
            change={(zone) => set({ zone })}
          />
          {problem('zone') || (currentZone(time.zone) === mine && <small>The zone of this browser.</small>)}
        </div>
      </div>
      {problem('form')}
      <div className="event-buttons">
        <Button type="submit" variant="primary">
          {action}
        </Button>
        <Button variant="quiet" onClick={cancel}>
          Cancel
        </Button>
      </div>
    </form>
  )
}
