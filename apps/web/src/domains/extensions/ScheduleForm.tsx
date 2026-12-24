import { useEffect, useId, useRef, useState } from 'react'
import { DAYS, PolvoApiError, type Day, type ScheduleTime } from '../../api'
import { Button } from '../../ui/Button'
import { SearchSelect } from '../../ui/SearchSelect'
import { browserZone, dayName, readTime, timeText, zones, zoneText } from './scheduleWords'

const choice = (time: string) => ({ value: time, label: timeText(time), keywords: time })

/** Every half hour. Any other time can be typed. */
const TIMES = Array.from({ length: 48 }, (_, at) =>
  choice(`${String(at >> 1).padStart(2, '0')}:${at % 2 ? '30' : '00'}`),
)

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
  const [wrong, setWrong] = useState<{ at: 'days' | 'zone' | 'form'; why: string }>()
  const days = useRef<HTMLDivElement>(null)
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
  const times = TIMES.some(({ value }) => value === time.at)
    ? TIMES
    : [...TIMES, choice(time.at)].sort((a, b) => a.value.localeCompare(b.value))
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
        const failed = await save(time)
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
          <strong>Time</strong>
          <SearchSelect
            label="Choose a time"
            placeholder="Type any time, such as 8:15"
            value={time.at}
            options={times}
            typed={(text) => {
              const at = readTime(text)
              return at && !times.some(({ value }) => value === at) ? choice(at) : undefined
            }}
            change={(at) => set({ at })}
          />
        </div>
        <div className="stack">
          <strong>Time zone</strong>
          <SearchSelect
            label="Choose a time zone"
            placeholder="Search a city, such as Lisbon"
            value={time.zone}
            options={zones(time.zone, mine).map((zone) => ({ value: zone, label: zoneText(zone), keywords: zone }))}
            change={(zone) => set({ zone })}
          />
          {problem('zone') || (time.zone === mine && <small>The zone of this browser.</small>)}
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
