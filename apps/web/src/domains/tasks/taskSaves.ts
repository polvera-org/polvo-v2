import { useSyncExternalStore } from 'react'
import type { TaskSummary } from '../../api'

/*
 * The changes to tasks that are on their way, by space. They are kept here, outside every screen, so that a
 * change is saved after the ones before it and is not dropped, whatever the screen shows meanwhile.
 */

export type TaskChange = {
  /** The list with this change. */
  next: TaskSummary[]
  /** The part of a task that changes. Without it, the caller shows a failure. */
  what?: string
  /** Writes it. It calls `check` before each write, which throws once the session is over. */
  work: (check: () => void) => Promise<void>
}

export type SpaceSaves = {
  /** The list with every change that is on its way. Null when none is. */
  tasks: TaskSummary[] | null
  /** The changes that failed. Each one stays until it is dismissed, or until the same thing is saved. */
  errors: { what: string; why: string }[]
  /** Counts the changes, so that a list loaded meanwhile is known to be old. */
  revision: number
}

type Queue = {
  /** Ends when the last change is done. */
  last: Promise<unknown>
  unsaved: number
  /** The list as far as it is saved, and whether a change failed since. */
  saved: TaskSummary[]
  failed: boolean
}

const none: SpaceSaves = { tasks: null, errors: [], revision: 0 }
const queues = new Map<string, Queue>()
let spaces = new Map<string, SpaceSaves>()
const watchers = new Set<() => void>()
/** Called with the list, and what of it is saved, once the last change of a space is done. */
const finished = new Set<(spaceId: string, tasks: TaskSummary[], saved: TaskSummary[]) => void>()

export const taskSaves = (spaceId: string) => spaces.get(spaceId) ?? none
const ask = (event: BeforeUnloadEvent) => event.preventDefault()

function tell() {
  // What is not saved is gone with the tab, so the browser asks first.
  if (queues.size) window.addEventListener('beforeunload', ask)
  else window.removeEventListener('beforeunload', ask)
  watchers.forEach((watcher) => watcher())
}

function update(spaceId: string, next: Partial<SpaceSaves>) {
  spaces.set(spaceId, { ...taskSaves(spaceId), ...next })
  tell()
}

const watch = (watcher: () => void) => {
  watchers.add(watcher)
  return () => void watchers.delete(watcher)
}

export const useTaskSaves = (spaceId: string) => useSyncExternalStore(watch, () => taskSaves(spaceId))

export function onTasksSaved(on: (spaceId: string, tasks: TaskSummary[], saved: TaskSummary[]) => void) {
  finished.add(on)
  return () => void finished.delete(on)
}

/** Saves a change after the ones before it. `saved` is the list without it. Says whether it was saved. */
export function saveTask(spaceId: string, saved: TaskSummary[], { next, what, work }: TaskChange): Promise<boolean> {
  const queue = queues.get(spaceId) ?? { last: Promise.resolve(), unsaved: 0, saved, failed: false }
  queues.set(spaceId, queue)
  queue.unsaved++
  const check = () => {
    if (queues.get(spaceId) !== queue) throw new Error('Signed out')
  }
  const settle = (why?: string) => {
    if (queues.get(spaceId) !== queue) return false
    queue.unsaved--
    if (why !== undefined) queue.failed = true
    else if (!queue.failed) queue.saved = next
    if (what) {
      const others = taskSaves(spaceId).errors.filter((error) => error.what !== what)
      update(spaceId, { errors: why === undefined ? others : [...others, { what, why }] })
    }
    if (!queue.unsaved) {
      queues.delete(spaceId)
      const tasks = queue.failed ? queue.saved : taskSaves(spaceId).tasks!
      finished.forEach((on) => on(spaceId, tasks, queue.saved))
      update(spaceId, { tasks: null })
    }
    return why === undefined
  }
  const done = queue.last
    .then(() => {
      check()
      return work(check)
    })
    .then(
      () => settle(),
      (err) => settle(err instanceof Error ? err.message : String(err)),
    )
  queue.last = done
  update(spaceId, { tasks: next, revision: taskSaves(spaceId).revision + 1 })
  return done
}

/** Resolves once nothing of a space is on its way. */
export const tasksSettled = (spaceId: string) => queues.get(spaceId)?.last

export function dismissTaskErrors(spaceId: string, which: (error: SpaceSaves['errors'][number]) => boolean = () => true) {
  update(spaceId, { errors: taskSaves(spaceId).errors.filter((error) => !which(error)) })
}

/** The session is over: nothing that waits is sent for whoever signs in next. */
export function forgetTaskSaves() {
  queues.clear()
  spaces = new Map()
  tell()
}
