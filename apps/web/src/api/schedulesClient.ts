import { requestJson, requestRemoval } from './client'

export const DAYS = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'] as const
export type Day = (typeof DAYS)[number]

/** Some days of the week, at one time of the day in one zone. */
export interface ScheduleTime {
  days: Day[]
  /** `HH:MM` */
  at: string
  /** A name such as `Europe/Lisbon`. */
  zone: string
}

/** When an event of Polvo's own comes. */
export interface Schedule extends ScheduleTime {
  id: number
  /** What a workflow is turned on for. */
  event: string
  next_at: string
  /** Why it cannot start. `next_at` then means nothing. */
  problem?: string
}

const url = (spaceId: string) => `/api/v1/spaces/${encodeURIComponent(spaceId)}/schedules`

// Every change answers with all of them, the oldest first.
const request = async (path: string, method: string, time?: ScheduleTime) => {
  const body = time && JSON.stringify({ days: time.days, at: time.at, zone: time.zone })
  return (await requestJson<{ schedules: Schedule[] }>(path, { method, body })).schedules
}

export const listSchedules = (spaceId: string) => request(url(spaceId), 'GET')
/** The new one is the last of the answer. */
export const addSchedule = (spaceId: string, time: ScheduleTime) => request(url(spaceId), 'POST', time)
export const changeSchedule = (spaceId: string, id: number, time: ScheduleTime) =>
  request(`${url(spaceId)}/${id}`, 'PUT', time)
/** Also turns off the workflows that are on for its event. */
export const removeSchedule = async (spaceId: string, id: number) =>
  (await requestRemoval<{ schedules: Schedule[] }>(`${url(spaceId)}/${id}`)).schedules
