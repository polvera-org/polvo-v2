import { useCallback, useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { deleteTask, listTasks, mapApiErrorCode, PolvoApiError, useSpaceData, type TaskStatus, type TaskSummary } from '../../api'
import type { Doc, SaveFile } from '../../shared/model'
import { readSpaceDoc } from '../files/spaceFiles'
import { newTask, setField, setTitle, taskId } from './taskFile'
import { inStatus, lastOrder, moveOrders, placeTask } from './taskOrder'
import {
  dismissTaskErrors,
  flushTaskSaves,
  onTasksSaved,
  saveTask,
  taskSaves,
  useTaskSaves,
  type TaskChange,
} from './taskSaves'

const changes = ['files.changed', 'tasks.changed']
/** Folders with these names are left out of the files of a space. */
const hiddenNames = ['dist', 'target']
export const messageOf = (err: unknown) => (err instanceof Error ? err.message : String(err))
export const taskFolder = (id: string) => `tasks/${id}/`
export const taskPath = (id: string) => `${taskFolder(id)}${id}.md`
export const commentsPath = (id: string) => `${taskFolder(id)}comments.jsonl`

/**
 * The tasks of a space, and the ways to change them. A change shows at once, and is then saved by `taskSaves`,
 * which outlives this. If the server cannot be reached the change waits. If it fails otherwise, the list
 * goes back to what is saved.
 */
export function useTasks(
  spaceId: string,
  docs: Doc[],
  { save, createFile }: { save: SaveFile; createFile: (path: string, text?: string) => Promise<unknown> },
) {
  const [loadError, setLoadError] = useState<string | null>(null)
  const saves = useTaskSaves(spaceId)
  // The last list that is saved.
  const saved = useRef<TaskSummary[]>([])
  // A list loaded while a change is on its way would undo it on screen.
  const load = useCallback(async (id: string) => {
    const before = taskSaves(id).revision
    const next = await listTasks(id).catch((err) => {
      setLoadError(messageOf(err))
      throw err
    })
    setLoadError(null)
    const now = taskSaves(id)
    if (now.tasks || now.revision !== before) throw new Error('The list is out of date')
    saved.current = next
    return next
  }, [])
  const [loaded, setTasks, , reload] = useSpaceData(spaceId, changes, load)
  const tasks = saves.tasks ?? loaded
  const shown = useRef<TaskSummary[]>([])
  shown.current = tasks ?? []

  useEffect(
    () =>
      onTasksSaved((id, list, onDisk) => {
        if (id !== spaceId) return
        saved.current = onDisk
        // At once, so that no frame shows the list from before the changes.
        flushSync(() => setTasks(list))
        reload()
      }),
    [spaceId, setTasks, reload],
  )

  /** `what` is the part of the task that changes. Without it, the caller shows a failure. */
  function change(id: string, next: TaskSummary[], work: TaskChange['work'], what?: string): Promise<boolean> {
    shown.current = next
    return saveTask(spaceId, saved.current, { id, what, next, work })
  }

  /** Changes one part of the newest text of a task, and tries again if someone else was faster. */
  async function edit(id: string, part: (text: string) => string, check: () => void) {
    let { text, revision = '' } = await readSpaceDoc(spaceId, taskPath(id))
    for (let tries = 0; tries < 4; tries++) {
      const next = part(text)
      if (next === text) return
      check()
      const result = await save(taskPath(id), next, revision)
      if (result.ok) return
      if (result.unreachable) throw new PolvoApiError(mapApiErrorCode('network_error', result.error))
      if (!result.conflict) throw new Error(result.error)
      if (!result.conflict.current_revision) throw new Error('This task was deleted.')
      text = result.conflict.current_text ?? ''
      revision = result.conflict.current_revision
    }
    throw new Error('Someone else is changing this task. Try again.')
  }

  function setStatus(id: string, status: TaskStatus) {
    const task = shown.current.find((task) => task.id === id)
    if (!task || (task.status === status && !task.unknown_status)) return
    // Done tasks go by time.
    const order = status === 'done' ? undefined : lastOrder(shown.current, status)
    const next = { ...task, status, order, unknown_status: undefined, updated_at: new Date().toISOString() }
    void change(
      id,
      placeTask(shown.current, next),
      (check) => edit(id, (text) => setField(setField(text, 'status', status), 'order', order ?? null), check),
      `place/${id}`,
    )
  }

  return {
    tasks,
    /** The list without changes that are on their way or failed. Read it after `tasks` changed. */
    saved,
    loadError,
    /** Loads the list again, as after a load that failed. */
    reload,
    error: saves.errors.findLast((error) => error.what)?.why,
    /** Whether a change is on its way. */
    saving: Boolean(saves.tasks) && !saves.waiting,
    /** Why changes wait, and the tasks they are for. */
    waiting: saves.waiting,
    unsaved: saves.unsaved,
    dismissError: () => dismissTaskErrors(spaceId),
    /** `saved` says whether the file is there. */
    add(title: string): { id: string; saved: Promise<boolean> } {
      const taken = new Set(hiddenNames)
      for (const { id } of shown.current) taken.add(id.toLowerCase())
      for (const { path } of docs) {
        const [root, name] = path.split('/')
        if (root === 'tasks') taken.add(name.toLowerCase())
      }
      let id = taskId(title, taken)
      const order = lastOrder(shown.current, 'todo')
      const task: TaskSummary = { id, title, status: 'todo', order, updated_at: new Date().toISOString(), comments: 0 }
      const saved = change(id, placeTask(shown.current, task), async (check) => {
        const text = newTask(title, order)
        for (;;) {
          check()
          try {
            await createFile(taskPath(id), text)
            return
          } catch (err) {
            if (!(err instanceof PolvoApiError && err.mapped.code === 'already_exists')) throw err
            // An earlier try whose answer was lost can have made it. A folder alone has no file to read.
            const there = await readSpaceDoc(spaceId, taskPath(id)).catch((err) => {
              if (err instanceof PolvoApiError && err.mapped.code === 'network_error') throw err
              return null
            })
            if (there?.text === text) return
            taken.add(id)
            id = taskId(title, taken)
          }
        }
      })
      return { id, saved }
    },
    /** Puts a task in a status, right under the last of the tasks `above` that is still there. */
    place(id: string, status: TaskStatus, above: string[]) {
      const task = shown.current.find((task) => task.id === id)
      if (!task) return
      if (status === 'done') return setStatus(id, status)
      const group = inStatus(shown.current, status)
      const from = group.indexOf(task)
      if (from < 0) group.push(task)
      const others = group.filter((other) => other !== task)
      const to = others.findLastIndex((other) => above.includes(other.id)) + 1
      if (to === from) return
      const orders = moveOrders(group, group.indexOf(task), to)
      const numbers = new Map(orders.map(({ id, order }) => [id, order]))
      const changes = from < 0 ? { status, unknown_status: undefined } : {}
      others.splice(to, 0, { ...task, ...changes })
      const now = new Date().toISOString()
      const next = others.map((task) =>
        numbers.has(task.id) ? { ...task, order: numbers.get(task.id), updated_at: now } : task,
      )
      const rest = shown.current.filter((other) => other !== task && other.status !== status)
      const work: TaskChange['work'] = async (check) => {
        for (const { id: changed, order } of orders) {
          const part = (text: string) => {
            const placed = changed === id && from < 0 ? setField(text, 'status', status) : text
            return setField(placed, 'order', order)
          }
          await edit(changed, part, check)
        }
      }
      void change(id, [...rest, ...next], work, `place/${id}`)
    },
    setStatus,
    /** Only says who should do it: nobody starts. */
    assign(id: string, assignee: string | null) {
      const next = shown.current.map((task) => (task.id === id ? { ...task, assignee: assignee ?? undefined } : task))
      const work: TaskChange['work'] = (check) => edit(id, (text) => setField(text, 'assignee', assignee), check)
      void change(id, next, work, `assignee/${id}`)
    },
    /** Says whether the new title is saved. */
    async rename(id: string, title: string): Promise<boolean> {
      if (!shown.current.some((task) => task.id === id)) return false
      const next = shown.current.map((task) => (task.id === id ? { ...task, title } : task))
      return change(id, next, (check) => edit(id, (text) => setTitle(text, title), check), `title/${id}`)
    },
    /** Resolves once the task is gone, and fails if it is not. */
    async remove(id: string) {
      await flushTaskSaves(spaceId)
      await deleteTask(spaceId, id)
      shown.current = shown.current.filter((task) => task.id !== id)
      saved.current = saved.current.filter((task) => task.id !== id)
      dismissTaskErrors(spaceId, ({ what }) => Boolean(what?.endsWith(`/${id}`)))
      setTasks(shown.current)
    },
  }
}
