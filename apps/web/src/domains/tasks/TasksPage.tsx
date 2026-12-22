import { KanbanIcon, ListBulletsIcon, PlusIcon, XIcon } from '@phosphor-icons/react'
import { useContext, useEffect, useRef, useState } from 'react'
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
import { taskButton } from './TaskItem'
import { TaskList } from './TaskList'
import { TaskView } from './TaskView'
import { taskPath, useTasks } from './useTasks'
import './tasks.css'

/** The tasks of a space as a board or a list, and the open task beside it. */
export function TasksPage({
  frame,
  spaceId,
  agents,
  docs,
  current,
  setCurrent,
  open,
  save,
  loadFile,
  createFile,
}: {
  frame: PageFrame
  spaceId: string
  agents: Agent[]
  docs: Doc[]
  /** The open task. */
  current: string | null
  setCurrent: (id: string | null) => void
  open: Open
} & Pick<ContentProps, 'save' | 'loadFile' | 'createFile'>) {
  const space = useContext(SpacePrefix)
  const { tasks, loadError, error, dismissError, add, place, setStatus, rename, remove } = useTasks(spaceId, docs, {
    save,
    createFile,
  })
  const [chosen, choose] = useStored<'list' | 'board' | null>('tasks-view', null)
  // The one that a phone shows of the board.
  const [column, setColumn] = useStored<TaskStatus>('tasks-column', 'todo')
  const view = chosen ?? (frame.compact ? 'list' : 'board')
  // Comments that are not sent yet, by task.
  const [comments, setComments] = useStored<Record<string, string>>('task-comments', {})
  const setComment = (id: string, text: string) =>
    setComments(({ [id]: _, ...others }) => (text ? { ...others, [id]: text } : others))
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
  // A new task can be far down.
  useEffect(() => {
    if (added) taskButton(added)?.parentElement!.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  }, [added])

  const close = () => {
    const row = current && taskButton(current)
    setCurrent(null)
    // The list can be out of reach until the task is gone.
    if (row) requestAnimationFrame(() => row.focus({ preventScroll: true }))
  }
  const task = tasks?.find(({ id }) => id === current)
  const shared = {
    current,
    open: setCurrent,
    openFile: (id: string) => open({ kind: 'file', id: taskPath(id) }),
    place,
    setStatus,
  }

  return (
    <div className="side-page">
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
                setAdded(add(typed))
                setTitle('')
                setColumn('todo')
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
            </form>
            {(error || loadError) && (
              <div className="pv-error" role="alert">
                <span>{error ?? `Could not load the tasks. ${loadError}`}</span>
                {error && (
                  <Button aria-label="Dismiss" onClick={dismissError}>
                    <XIcon size={14} />
                  </Button>
                )}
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
            comment={comments[current] ?? ''}
            setComment={(text) => setComment(current, text)}
            open={open}
            save={save}
            loadFile={loadFile}
            setStatus={(status) => setStatus(current, status)}
            rename={(title) => rename(current, title)}
            remove={async () => {
              await remove(current)
              setDraft(space, taskPath(current), null)
              setComment(current, '')
              setCurrent(null)
            }}
            close={close}
          />
        )}
      </div>
    </div>
  )
}
