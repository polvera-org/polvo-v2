import { PlusIcon, XIcon } from '@phosphor-icons/react'
import { useContext, useEffect, useRef, useState } from 'react'
import { TasksArt } from '../../app/emptyArt'
import { PageEmpty, type PageFrame } from '../../app/SidePage'
import type { ContentProps } from '../../app/Content'
import { SpacePrefix, useStored, type Agent, type Doc, type Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { setDraft } from '../files/drafts'
import { TaskList, taskRow } from './TaskList'
import { TaskView } from './TaskView'
import { taskPath, useTasks } from './useTasks'
import './tasks.css'

/** The tasks of a space: a list by priority, and the open task beside it. */
export function TasksPage({
  frame,
  spaceId,
  agents,
  docs,
  open,
  save,
  loadFile,
  createFile,
}: {
  frame: PageFrame
  spaceId: string
  agents: Agent[]
  docs: Doc[]
  open: Open
} & Pick<ContentProps, 'save' | 'loadFile' | 'createFile'>) {
  const space = useContext(SpacePrefix)
  const { tasks, loadError, error, dismissError, add, move, setStatus, rename, remove } = useTasks(spaceId, docs, {
    save,
    createFile,
  })
  const [current, setCurrent] = useStored<string | null>('task-open', null)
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
    if (added) taskRow(added)?.parentElement!.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  }, [added])

  const close = () => {
    const row = current && taskRow(current)
    setCurrent(null)
    // The list can be out of reach until the task is gone.
    if (row) requestAnimationFrame(() => row.focus({ preventScroll: true }))
  }
  const task = tasks?.find(({ id }) => id === current)

  return (
    <div className="side-page">
      <div className="side-page-main tasks">
        <section className="tasks-col" aria-label="Tasks" inert={frame.compact && Boolean(current)}>
          {frame.head()}
          <div className="tasks-scroll">
            <form
              className="task-add"
              onSubmit={(event) => {
                event.preventDefault()
                const typed = title.trim().replace(/\s+/g, ' ')
                if (!typed || !tasks) return
                setAdded(add(typed))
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
              tasks && (
                <TaskList
                  tasks={tasks}
                  current={current}
                  open={setCurrent}
                  openFile={(id) => open({ kind: 'file', id: taskPath(id) })}
                  move={move}
                  setStatus={setStatus}
                />
              )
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
