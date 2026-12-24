import { useSyncExternalStore } from 'react'
import { PolvoApiError, type TaskSummary } from '../../api'

/*
 * The changes to tasks that are on their way, by space. They are kept here, outside every screen, so that a
 * change is saved after the ones before it and is not dropped, whatever the screen shows meanwhile.
 */

export type TaskChange = {
  /** The task it changes. */
  id: string
  /** The part of the task that changes. Without it, the caller shows a failure. */
  what?: string
  /** The list with this change. */
  next: TaskSummary[]
  /** Writes it. It calls `check` before each write, which throws once the session is over. */
  work: (check: () => void) => Promise<void>
}

export type SpaceSaves = {
  /** The list with every change that is on its way. Null when none is. */
  tasks: TaskSummary[] | null
  /** Why the changes wait: the server cannot be reached. */
  waiting: string | null
  /** The tasks with a change that waits. */
  unsaved: ReadonlySet<string>
  /** The changes that failed for good. Each stays until it is dismissed, or the same thing is saved. */
  errors: { what?: string; why: string }[]
  /** The notice about waiting changes was closed. */
  quiet: boolean
  /** Counts the changes, so that a list loaded meanwhile is known to be old. */
  revision: number
}

type Queue = {
  jobs: (TaskChange & { done: (saved: boolean) => void })[]
  /** The list as far as it is saved, and whether a change failed since. */
  saved: TaskSummary[]
  failed: boolean
  running: Promise<void> | null
  /** The next try, while its changes wait. */
  again?: ReturnType<typeof setTimeout>
}

/** Waiting changes are tried again this often, until the server is reached. */
const againAfter = 5_000

const none: SpaceSaves = { tasks: null, waiting: null, unsaved: new Set(), errors: [], quiet: false, revision: 0 }
const queues = new Map<string, Queue>()
let spaces: ReadonlyMap<string, SpaceSaves> = new Map()
const watchers = new Set<() => void>()
/** Called with the list, and what of it is saved, once the last change of a space is done. */
const finished = new Set<(spaceId: string, tasks: TaskSummary[], saved: TaskSummary[]) => void>()

export const taskSaves = (spaceId: string) => spaces.get(spaceId) ?? none
const countUnsaved = () => [...queues.values()].reduce((count, { jobs }) => count + jobs.length, 0)
const ask = (event: BeforeUnloadEvent) => event.preventDefault()

function update(spaceId: string, next: Partial<SpaceSaves>) {
  spaces = new Map(spaces).set(spaceId, { ...taskSaves(spaceId), ...next })
  tell()
}

function tell() {
  // What is not saved is gone with the tab, so the browser asks first.
  if (countUnsaved()) window.addEventListener('beforeunload', ask)
  else window.removeEventListener('beforeunload', ask)
  watchers.forEach((watcher) => watcher())
}

const watch = (watcher: () => void) => {
  watchers.add(watcher)
  return () => void watchers.delete(watcher)
}

export const useTaskSaves = (spaceId: string) => useSyncExternalStore(watch, () => taskSaves(spaceId))
export const useAllTaskSaves = () => useSyncExternalStore(watch, () => spaces)
export const useUnsavedCount = () => useSyncExternalStore(watch, countUnsaved)

export function onTasksSaved(on: (spaceId: string, tasks: TaskSummary[], saved: TaskSummary[]) => void) {
  finished.add(on)
  return () => void finished.delete(on)
}

/** Saves a change after the ones before it. `saved` is the list without it. Says whether it was saved. */
export function saveTask(spaceId: string, saved: TaskSummary[], change: TaskChange): Promise<boolean> {
  let queue = queues.get(spaceId)
  if (!queue) queues.set(spaceId, (queue = { jobs: [], saved, failed: false, running: null }))
  const { jobs } = queue
  return new Promise((done) => {
    jobs.push({ ...change, done })
    const { revision, waiting, unsaved } = taskSaves(spaceId)
    update(spaceId, {
      tasks: change.next,
      revision: revision + 1,
      unsaved: waiting ? new Set([...unsaved, change.id]) : unsaved,
    })
    void run(spaceId, queue)
  })
}

function run(spaceId: string, queue: Queue): Promise<void> {
  clearTimeout(queue.again)
  queue.running ??= drain(spaceId, queue).finally(() => (queue.running = null))
  return queue.running
}

async function drain(spaceId: string, queue: Queue) {
  // The first change starts after its caller is done.
  await null
  const forgotten = () => queues.get(spaceId) !== queue
  const check = () => {
    if (forgotten()) throw new Error('Signed out')
  }
  let last: TaskSummary[] = queue.saved
  while (queue.jobs.length && !forgotten()) {
    const job = queue.jobs[0]
    let why: string | undefined
    try {
      await job.work(check)
    } catch (err) {
      why = err instanceof Error ? err.message : String(err)
      if (err instanceof PolvoApiError && err.mapped.code === 'network_error') {
        if (forgotten()) return
        update(spaceId, { waiting: why, unsaved: new Set(queue.jobs.map(({ id }) => id)) })
        queue.again = setTimeout(() => void run(spaceId, queue), againAfter)
        return
      }
    }
    if (forgotten()) return
    queue.jobs.shift()
    last = job.next
    if (why !== undefined) queue.failed = true
    else if (!queue.failed) queue.saved = job.next
    const others = taskSaves(spaceId).errors.filter((error) => !job.what || error.what !== job.what)
    update(spaceId, {
      errors: why === undefined ? others : [...others, { what: job.what, why }],
      waiting: null,
      unsaved: none.unsaved,
      quiet: false,
    })
    job.done(why === undefined)
  }
  if (forgotten()) return
  queues.delete(spaceId)
  const tasks = queue.failed ? queue.saved : last
  finished.forEach((on) => on(spaceId, tasks, queue.saved))
  update(spaceId, { tasks: null })
}

/** Resolves once nothing of a space is on its way, and fails if changes have to wait. */
export async function flushTaskSaves(spaceId: string) {
  const queue = queues.get(spaceId)
  if (!queue) return
  await run(spaceId, queue)
  const { waiting } = taskSaves(spaceId)
  if (waiting) throw new Error(waiting)
}

export function dismissTaskErrors(spaceId: string, which: (error: SpaceSaves['errors'][number]) => boolean = () => true) {
  const { errors } = taskSaves(spaceId)
  if (errors.some(which)) update(spaceId, { errors: errors.filter((error) => !which(error)) })
}

export const quietTaskSaves = (spaceId: string) => update(spaceId, { quiet: true })

/** The session is over: nothing that waits is sent for whoever signs in next. */
export function forgetTaskSaves() {
  const jobs = [...queues.values()].flatMap((queue) => queue.jobs)
  for (const { again } of queues.values()) clearTimeout(again)
  queues.clear()
  spaces = new Map()
  tell()
  for (const { done } of jobs) done(false)
}
