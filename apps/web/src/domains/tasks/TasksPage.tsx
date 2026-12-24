import { KanbanIcon, ListBulletsIcon, PlusIcon } from '@phosphor-icons/react'
import { useContext, useEffect, useLayoutEffect, useRef, useState, type DragEvent } from 'react'
import { flushSync } from 'react-dom'
import type { TaskStatus } from '../../api'
import { TasksArt } from '../../app/emptyArt'
import { PageEmpty, type PageFrame } from '../../app/SidePage'
import type { ContentProps } from '../../app/Content'
import { SpacePrefix, useStored, type Agent, type Doc, type Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Segments } from '../../ui/Segments'
import { setDraft } from '../files/drafts'
import { TaskBoard } from './TaskBoard'
import { NotAdded, NotSaved, Saving, Waiting } from './TaskErrors'
import { taskButton } from './TaskItem'
import { TaskList } from './TaskList'
import { TaskView } from './TaskView'
import { taskPath, type useTasks } from './useTasks'
import { dismissTaskErrors } from './taskSaves'
import './tasks.css'

/** Text that was typed and is not saved yet, by task. */
function useTyped(name: string) {
  const [texts, setTexts] = useStored<Record<string, string>>(name, {})
  const set = (id: string, text: string | null) =>
    setTexts(({ [id]: _, ...others }) => (text === null ? others : { ...others, [id]: text }))
  /** Brings back what was not saved, unless there is newer text. */
  const restore = (id: string, text: string) => setTexts((texts) => ({ [id]: text, ...texts }))
  /** Forgets what was saved, but not what was typed since. */
  const saved = (id: string, text: string) =>
    setTexts((texts) => {
      const { [id]: now, ...others } = texts
      return now === text ? others : texts
    })
  return { texts, set, saved, restore }
}

/** A new task until the server has it. */
type NewTask = { key: string; id: string; title: string }
/** The ones this tab is sending. Any other one was not added. */
const sending = new Set<string>()

/** A file dropped beside the open task: the browser would leave Polvo to open it. */
function ignoreFiles(event: DragEvent) {
  if (!event.dataTransfer.types.includes('Files')) return
  event.preventDefault()
  event.dataTransfer.dropEffect = 'none'
}

/** The tasks of a space as a board or a list, and the open task beside it. */
export function TasksPage({
  frame,
  spaceId,
  agents,
  docs,
  current,
  setCurrent,
  open,
  startChat,
  save,
  loadFile,
  tasks: taskList,
}: {
  frame: PageFrame
  spaceId: string
  agents: Agent[]
  docs: Doc[]
  /** The open task. */
  current: string | null
  setCurrent: (id: string | null) => void
  open: Open
  /** Opens a new chat with a title, and a text in its field. */
  startChat: (agent: string, draft: string, title: string) => void
  tasks: ReturnType<typeof useTasks>
} & Pick<ContentProps, 'save' | 'loadFile'>) {
  const space = useContext(SpacePrefix)
  const { tasks, saved, loadError, reload, error, saving, waiting, unsaved, dismissError } = taskList
  const { add, place, setStatus, assign, rename, remove } = taskList
  const [chosen, choose] = useStored<'list' | 'board' | null>('tasks-view', null)
  // The one that a phone shows of the board.
  const [column, setColumn] = useStored<TaskStatus>('tasks-column', 'todo')
  const view = chosen ?? (frame.compact ? 'list' : 'board')
  const comments = useTyped('task-comments')
  const titles = useTyped('task-titles')
  const [newTasks, setNewTasks] = useStored<NewTask[]>('tasks-new', [])
  const notAdded = tasks || loadError ? newTasks.filter(({ key }) => !sending.has(key)) : []
  const field = useRef<HTMLInputElement>(null)
  const [title, setTitle] = useState('')
  const [added, setAdded] = useState<string | null>(null)

  useEffect(() => {
    function key(event: KeyboardEvent) {
      if (event.key !== 'n' || event.metaKey || event.ctrlKey || event.altKey) return
      const target = event.target as Element
      if (target.closest('input, textarea, [contenteditable="true"], dialog, [popover]')) return
      event.preventDefault()
      field.current?.focus()
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [])
  // Opening the page tries a list that did not load again. What was not added shows here.
  useEffect(() => {
    reload()
    dismissTaskErrors(spaceId, ({ what }) => !what)
  }, [spaceId, reload])
  // A new task can be far down.
  useEffect(() => {
    if (added) taskButton(added)?.parentElement!.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  }, [added])

  const task = tasks?.find(({ id }) => id === current)
  const forget = (id: string) => {
    comments.set(id, null)
    titles.set(id, null)
  }
  /** Closes the task, and gives the focus to a row of the list. */
  const close = (next = current) => {
    if (current && tasks && !task) forget(current)
    // The list is out of reach until the task is gone.
    flushSync(() => setCurrent(null))
    if (next) taskButton(next)?.focus({ preventScroll: true })
  }
  const addTask = (title: string) => {
    const { id, saved } = add(title)
    setAdded(id)
    setColumn('todo')
    const key = `${Date.now()}-${Math.random()}`
    sending.add(key)
    setNewTasks((tasks) => [...tasks, { key, id, title }])
    void saved.then((ok) => {
      sending.delete(key)
      // Also when it failed: the page shows it from now on.
      setNewTasks((tasks) => tasks.filter((task) => !ok || task.key !== key))
    })
  }
  const drop = (tasks: NewTask[]) =>
    setNewTasks((all) => all.filter(({ key }) => !tasks.some((task) => task.key === key)))
  // The server can have saved one without its answer coming back.
  useLayoutEffect(() => {
    const there = notAdded.filter((one) => saved.current.some(({ id, title }) => id === one.id && title === one.title))
    if (there.length) drop(there)
  }, [tasks])
  const shared = {
    agents,
    current,
    open: setCurrent,
    openFile: (id: string) => open({ kind: 'file', id: taskPath(id) }),
    place,
    setStatus,
    unsaved,
  }

  return (
    <div className="side-page" onDragOver={ignoreFiles} onDrop={ignoreFiles}>
      <div className="side-page-main tasks">
        <section className="tasks-col" aria-label="Tasks" inert={frame.compact && Boolean(current)}>
          {frame.head(
            <Segments
              label="View"
              options={[
                { value: 'list', name: 'List', icon: <ListBulletsIcon /> },
                { value: 'board', name: 'Board', icon: <KanbanIcon /> },
              ]}
              value={view}
              choose={choose}
            />,
          )}
          <div className="tasks-scroll" data-view={tasks?.length ? view : undefined}>
            <form
              className="task-add"
              onSubmit={(event) => {
                event.preventDefault()
                const typed = title.trim().replace(/\s+/g, ' ')
                if (!typed || !tasks) return
                addTask(typed)
                setTitle('')
              }}
            >
              <PlusIcon />
              <Input
                bare
                ref={field}
                value={title}
                onChange={(event) => setTitle(event.target.value)}
                placeholder="Add a task"
                aria-label="Add a task"
                aria-keyshortcuts="N"
                autoComplete="off"
                enterKeyHint="done"
              />
              {/* A new task can still be on its way from before the page was left. */}
              {!waiting && (saving || newTasks.some(({ key }) => sending.has(key))) && <Saving />}
            </form>
            {notAdded.length > 0 && (
              <NotAdded
                titles={notAdded.map(({ title }) => title)}
                retry={() => {
                  drop(notAdded)
                  for (const { title } of notAdded) addTask(title)
                }}
                discard={() => drop(notAdded)}
              />
            )}
            {waiting && !current && <Waiting why={waiting} />}
            {error && !current && <NotSaved error={error} dismiss={dismissError} />}
            {loadError && !error && !waiting && (
              <div className="pv-error" role="alert">
                Could not load the tasks. {loadError}
              </div>
            )}
            {tasks?.length === 0 ? (
              <PageEmpty
                icon={<TasksArt />}
                title="Nothing to do yet"
                actions={
                  <Button variant="primary" onClick={() => field.current?.focus()}>
                    <PlusIcon />
                    Add your first task
                  </Button>
                }
              >
                <p>You and your agents share this list. The first task is the most important one.</p>
              </PageEmpty>
            ) : (
              tasks &&
              (view === 'board' ? (
                <TaskBoard
                  {...shared}
                  tasks={tasks}
                  compact={frame.compact}
                  column={column}
                  setColumn={setColumn}
                />
              ) : (
                <TaskList {...shared} tasks={tasks} />
              ))
            )}
          </div>
        </section>
        {current && (
          <TaskView
            key={current}
            spaceId={spaceId}
            id={current}
            task={task}
            gone={Boolean(tasks) && !task}
            compact={frame.compact}
            agents={agents}
            docs={docs}
            error={
              <>
                {waiting && <Waiting why={waiting} />}
                {error && <NotSaved error={error} dismiss={dismissError} />}
              </>
            }
            saving={saving && <Saving />}
            comment={comments.texts[current] ?? ''}
            setComment={(text) => comments.set(current, text || null)}
            commentSaved={(text) => comments.saved(current, text)}
            typedTitle={titles.texts[current] ?? null}
            typeTitle={(title) => titles.set(current, title)}
            open={open}
            startChat={(agent) => startChat(agent, `Work on the task /workspace/${taskPath(current)}`, task!.title)}
            save={save}
            loadFile={loadFile}
            setStatus={(status) => setStatus(current, status)}
            assign={(assignee) => assign(current, assignee)}
            rename={async (title, typed) => {
              if (await rename(current, title)) titles.saved(current, typed)
              else titles.restore(current, typed)
            }}
            remove={async () => {
              const at = tasks?.findIndex(({ id }) => id === current) ?? -1
              const near = tasks?.[at + 1] ?? tasks?.[at - 1]
              await remove(current)
              setDraft(space, taskPath(current), null)
              forget(current)
              close(near?.id ?? null)
            }}
            close={() => close()}
          />
        )}
      </div>
    </div>
  )
}
