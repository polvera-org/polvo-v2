import { useCallback, useEffect, useRef, useState } from 'react'
import { deleteTask, listTasks, PolvoApiError, useSpaceData, type TaskStatus, type TaskSummary } from '../../api'
import type { Doc, SaveFile } from '../../shared/model'
import { readSpaceDoc } from '../files/spaceFiles'
import { newTask, setField, setTitle, taskId } from './taskFile'
import { inStatus, lastOrder, moveOrders, placeTask } from './taskOrder'

const changes = ['files.changed', 'tasks.changed']
/** Folders with these names are left out of the files of a space. */
const hiddenNames = ['dist', 'target']
export const messageOf = (err: unknown) => (err instanceof Error ? err.message : String(err))
export const taskFolder = (id: string) => `tasks/${id}/`
export const taskPath = (id: string) => `${taskFolder(id)}${id}.md`
export const commentsPath = (id: string) => `${taskFolder(id)}comments.jsonl`

/**
 * The tasks of a space, and the ways to change them. A change shows at once, and is then saved. If that fails,
 * the list goes back to what is saved.
 *
 * Changes are saved one after another, so there must be one of these for as long as the space is shown.
 */
export function useTasks(
  spaceId: string,
  docs: Doc[],
  { save, createFile }: { save: SaveFile; createFile: (path: string, text?: string) => Promise<unknown> },
) {
  const [loadError, setLoadError] = useState<string | null>(null)
  // The changes that failed. Each one stays until it is dismissed, or until the same thing is saved.
  const [errors, setErrors] = useState<{ what: string; why: string }[]>([])
  // Changes that are not saved yet. A list loaded meanwhile would undo them on screen.
  const unsaved = useRef(0)
  const [saving, setSaving] = useState(false)
  // The last list that is saved, and whether the one on screen has a change that failed.
  const saved = useRef<TaskSummary[]>([])
  const failed = useRef(false)
  const changed = useRef(0)
  const load = useCallback(async (id: string) => {
    const before = changed.current
    const next = await listTasks(id).catch((err) => {
      setLoadError(messageOf(err))
      throw err
    })
    setLoadError(null)
    if (unsaved.current || changed.current !== before) throw new Error('The list is out of date')
    saved.current = next
    failed.current = false
    return next
  }, [])
  const [tasks, setTasks] = useSpaceData(spaceId, changes, load)
  const shown = useRef<TaskSummary[]>([])
  shown.current = tasks ?? []

  // What is not saved yet is gone with the page, so the browser asks first.
  useEffect(() => {
    if (!saving) return
    const ask = (event: BeforeUnloadEvent) => event.preventDefault()
    window.addEventListener('beforeunload', ask)
    return () => window.removeEventListener('beforeunload', ask)
  }, [saving])

  // One change at a time, so the last one wins.
  const queue = useRef(Promise.resolve())
  /** `what` is the part of a task that changes. Without it, the caller shows a failure. */
  function change(next: TaskSummary[], work: () => Promise<void>, what?: string): Promise<boolean> {
    const settle = (why?: string) =>
      setErrors((all) => {
        const others = all.filter((error) => error.what !== what)
        return what && why ? [...others, { what, why }] : others
      })
    unsaved.current++
    changed.current++
    setSaving(true)
    shown.current = next
    setTasks(next)
    const done = queue.current.then(work).then(
      () => {
        if (!failed.current) saved.current = next
        settle()
        return true
      },
      (err) => {
        failed.current = true
        settle(messageOf(err))
        return false
      },
    )
    queue.current = done.then(() => {
      unsaved.current--
      if (unsaved.current) return
      setSaving(false)
      void load(spaceId).then(setTasks, () => {
        if (failed.current && !unsaved.current) setTasks(saved.current)
      })
    })
    return done
  }

  /** Changes one part of the newest text of a task, and tries again if someone else was faster. */
  async function edit(id: string, part: (text: string) => string) {
    let { text, revision = '' } = await readSpaceDoc(spaceId, taskPath(id))
    for (let tries = 0; tries < 4; tries++) {
      const next = part(text)
      if (next === text) return
      const result = await save(taskPath(id), next, revision)
      if (result.ok) return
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
      placeTask(shown.current, next),
      () => edit(id, (text) => setField(setField(text, 'status', status), 'order', order ?? null)),
      `place/${id}`,
    )
  }

  return {
    tasks,
    /** The list without changes that are on their way or failed. Read it after `tasks` changed. */
    saved,
    loadError,
    error: errors.at(-1)?.why,
    /** Whether a change is on its way. */
    saving,
    dismissError: () => setErrors([]),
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
      const saved = change(placeTask(shown.current, task), async () => {
        for (;;) {
          try {
            await createFile(taskPath(id), newTask(title, order))
            return
          } catch (err) {
            if (!(err instanceof PolvoApiError && err.mapped.code === 'already_exists')) throw err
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
      const work = async () => {
        for (const { id: changed, order } of orders)
          await edit(changed, (text) => {
            const placed = changed === id && from < 0 ? setField(text, 'status', status) : text
            return setField(placed, 'order', order)
          })
      }
      void change([...rest, ...next], work, `place/${id}`)
    },
    setStatus,
    /** Only says who should do it: nobody starts. */
    assign(id: string, assignee: string | null) {
      const next = shown.current.map((task) => (task.id === id ? { ...task, assignee: assignee ?? undefined } : task))
      void change(next, () => edit(id, (text) => setField(text, 'assignee', assignee)), `assignee/${id}`)
    },
    /** Says whether the new title is saved. */
    async rename(id: string, title: string): Promise<boolean> {
      if (!shown.current.some((task) => task.id === id)) return false
      const next = shown.current.map((task) => (task.id === id ? { ...task, title } : task))
      return change(next, () => edit(id, (text) => setTitle(text, title)), `title/${id}`)
    },
    /** Resolves once the task is gone, and fails if it is not. */
    async remove(id: string) {
      await queue.current
      await deleteTask(spaceId, id)
      shown.current = shown.current.filter((task) => task.id !== id)
      saved.current = saved.current.filter((task) => task.id !== id)
      setErrors((all) => all.filter(({ what }) => !what.endsWith(`/${id}`)))
      setTasks(shown.current)
    },
  }
}
