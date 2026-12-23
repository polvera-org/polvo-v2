import { CaretDownIcon, DotsThreeIcon, FileTextIcon, TrashIcon, UploadSimpleIcon, XIcon } from '@phosphor-icons/react'
import { useContext, useEffect, useRef, useState, type ReactNode } from 'react'
import { flushSync } from 'react-dom'
import type { TaskStatus, TaskSummary } from '../../api'
import { DetailBar, PageEmpty } from '../../app/SidePage'
import { Sheet } from '../../shared/Preferences'
import type { Agent, Doc, Open, SaveFile } from '../../shared/model'
import { useFileDrop } from '../../shared/useFileDrop'
import { Button } from '../../ui/Button'
import { Textarea } from '../../ui/Input'
import { Menu } from '../../ui/Menu'
import { Sidebar } from '../../ui/Sidebar'
import { BackendContext } from '../backend/BackendProvider'
import { MarkdownDocument } from '../plans/PlanDocument'
import { RailButton } from '../workspace/sidebarShared'
import { StartChat } from './StartChat'
import { TaskAssigneeMenu } from './TaskAssignee'
import { TaskChats } from './TaskChats'
import { CommentForm, TaskComments } from './TaskComments'
import { TaskDescription } from './TaskDescription'
import { TaskFiles } from './TaskFiles'
import { statusNames, TaskStatusMenu } from './TaskStatusMenu'
import { useAddFiles, type AddLink } from './useAddFiles'
import { commentsPath, taskFolder, taskPath } from './useTasks'

/** An open task: its title, its description and what was said about it. */
export function TaskView({
  spaceId,
  id,
  task,
  gone,
  compact,
  agents,
  docs,
  error,
  saving,
  comment,
  setComment,
  commentSaved,
  typedTitle,
  typeTitle,
  open,
  startChat,
  save,
  loadFile,
  setStatus,
  assign,
  rename,
  remove,
  close,
}: {
  spaceId: string
  id: string
  /** Not there while the list loads, and when the file is gone. */
  task: TaskSummary | undefined
  gone: boolean
  /** On a phone it covers the list. */
  compact: boolean
  agents: Agent[]
  docs: Doc[]
  error: ReactNode
  saving: ReactNode
  comment: string
  setComment: (text: string) => void
  commentSaved: (text: string) => void
  /** A title that is not saved yet. */
  typedTitle: string | null
  typeTitle: (title: string | null) => void
  open: Open
  startChat: (agent: string) => void
  save: SaveFile
  loadFile: (path: string) => Promise<void>
  setStatus: (status: TaskStatus) => void
  assign: (assignee: string | null) => void
  /** Keeps `typed`, which `title` was made of, if it cannot be saved. */
  rename: (title: string, typed: string) => Promise<void>
  remove: () => Promise<void>
  close: () => void
}) {
  const doc = docs.find(({ path }) => path === taskPath(id))
  const comments = docs.find(({ path }) => path === commentsPath(id))
  const plan = docs.find(({ path }) => path === `${taskFolder(id)}plan.md`)
  const others = docs.filter((file) => file.path.startsWith(taskFolder(id)) && file !== doc && file !== comments)
  const unread = [doc, comments, plan].flatMap((file) => (file?.loaded === false ? [file.path] : [])).join('\n')
  useEffect(() => {
    for (const path of unread.split('\n').filter(Boolean)) void loadFile(path)
  }, [unread, loadFile])

  const { projects } = useContext(BackendContext)
  const placer = useRef<() => AddLink>(null)
  const placeLinks = () => placer.current?.() ?? (() => {})
  const upload = useAddFiles({ spaceId, id, loadFile, placeLinks })
  const { dropping, onDrag } = useFileDrop((files) => task && void upload.add(files))

  const page = useRef<HTMLElement>(null)
  const end = useRef<HTMLDivElement>(null)
  const [leaving, setLeaving] = useState(false)
  const [deleting, setDeleting] = useState(false)
  const title = task?.title ?? id

  /** On a phone the page slides out first, from where it is: a finger may have moved it. */
  const leave = async () => {
    if (compact) {
      flushSync(() => setLeaving(true))
      await Promise.allSettled(page.current!.getAnimations().map(({ finished }) => finished))
    }
    close()
  }
  const back = useRef(leave)
  back.current = leave
  useEffect(() => {
    if (!compact) return
    const element = page.current!
    const swiped = () => void back.current()
    element.addEventListener('swipeback', swiped)
    if (document.activeElement !== document.body)
      element.querySelector<HTMLButtonElement>('.detail-bar button')?.focus({ preventScroll: true })
    return () => element.removeEventListener('swipeback', swiped)
  }, [compact])

  return (
    <Sidebar
      as="section"
      name="open task"
      side="right"
      width={560}
      min={340}
      max={1000}
      share={0.5}
      ref={page}
      className="task-open"
      data-leaving={leaving || undefined}
      data-swipe-back={compact || undefined}
      aria-label="Task"
      // Before the editor, which would take the drop for itself.
      onDragEnterCapture={onDrag}
      onDragOverCapture={onDrag}
      onDragLeaveCapture={onDrag}
      onDropCapture={onDrag}
    >
      <DetailBar
        back={compact && { label: 'Back to tasks', click: () => void leave() }}
        actions={
          <>
            {task && <StartChat agents={agents} assignee={task.assignee} start={startChat} />}
            {task && (
              <Menu
                label="Actions for this task"
                items={[
                  {
                    name: 'Open as file',
                    icon: <FileTextIcon />,
                    run: () => open({ kind: 'file', id: taskPath(id) }),
                  },
                  { name: 'Delete task', icon: <TrashIcon />, run: () => setDeleting(true) },
                ]}
              >
                <DotsThreeIcon weight="bold" />
              </Menu>
            )}
            {!compact && (
              <RailButton title="Close task" click={close}>
                <XIcon />
              </RailButton>
            )}
          </>
        }
      >
        {task && (
          <TaskStatusMenu title="this task" status={task.status} change={setStatus}>
            {statusNames[task.status]}
            <CaretDownIcon className="task-status-caret" />
          </TaskStatusMenu>
        )}
        {task && <TaskAssigneeMenu assignee={task.assignee} agents={agents} change={assign} />}
      </DetailBar>
      {gone && !doc ? (
        <PageEmpty
          icon={<TrashIcon />}
          title="This task was deleted"
          actions={
            <Button variant="quiet" onClick={() => void leave()}>
              Close
            </Button>
          }
        />
      ) : (
        <div className="pv-content">
          {saving}
          {dropping && task && (
            <div className="pv-drop-files">
              <UploadSimpleIcon size={22} />
              Drop to add to this task
            </div>
          )}
          <div className="pv-content-scroll">
            <div className="task-page">
              {error}
              <TaskTitle title={title} typed={typedTitle} setTyped={typeTitle} rename={task && rename} />
              {doc && doc.loaded !== false && (
                <TaskDescription
                  doc={doc}
                  save={save}
                  agents={agents}
                  docs={docs}
                  open={open}
                  projects={projects}
                  placer={placer}
                  addFiles={(files) => void upload.add(files)}
                >
                  {(body) => <TaskFiles {...{ spaceId, id, body, docs, projects, open, upload, placeLinks }} />}
                </TaskDescription>
              )}
              {plan && plan.loaded !== false && (
                <section className="task-plan" aria-label="Plan">
                  <div className="md-doc pv-content-markdown">
                    <MarkdownDocument doc={plan} agents={agents} docs={docs} open={open} />
                  </div>
                </section>
              )}
              {task?.chats && <TaskChats chats={task.chats} agents={agents} open={open} />}
              {comments && <TaskComments doc={comments} agents={agents} docs={docs} open={open} />}
              <div ref={end} />
            </div>
          </div>
          {task && (
            <CommentForm
              spaceId={spaceId}
              task={id}
              text={comment}
              setText={setComment}
              saved={commentSaved}
              sent={async () => {
                await loadFile(commentsPath(id))
                requestAnimationFrame(() => end.current?.scrollIntoView({ block: 'end' }))
              }}
            />
          )}
        </div>
      )}
      {deleting && (
        <DeleteTask title={title} others={others.length} close={() => setDeleting(false)} remove={remove} />
      )}
    </Sidebar>
  )
}

/** The title is plain text until it is clicked. Enter or a click elsewhere saves it, Escape does not. */
function TaskTitle({
  title,
  typed,
  setTyped,
  rename,
}: {
  title: string
  typed: string | null
  setTyped: (typed: string | null) => void
  rename?: (title: string, typed: string) => Promise<void>
}) {
  const commit = () => {
    if (typed === null || !rename) return
    const next = typed.trim().replace(/\s+/g, ' ')
    if (next && next !== title) void rename(next, typed)
    else setTyped(null)
  }
  const leave = useRef(commit)
  leave.current = commit
  // A title that was not saved the last time is tried again.
  const ready = Boolean(rename)
  useEffect(() => {
    leave.current()
    return () => leave.current()
  }, [ready])
  return (
    <Textarea
      bare
      className="task-title"
      rows={1}
      aria-label="Title"
      spellCheck={false}
      readOnly={!rename}
      value={typed ?? title}
      onChange={(event) => setTyped(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing || (event.key !== 'Enter' && event.key !== 'Escape')) return
        event.preventDefault()
        const field = event.currentTarget
        if (event.key === 'Escape') flushSync(() => setTyped(null))
        field.blur()
      }}
    />
  )
}

function DeleteTask({
  title,
  others,
  close,
  remove,
}: {
  title: string
  /** How many files its folder holds besides the task and its comments. */
  others: number
  close: () => void
  remove: () => Promise<void>
}): ReactNode {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  return (
    <Sheet title="Delete this task?" close={close}>
      <div className="stack">
        <p>
          {others
            ? `“${title}”, its comments and ${others === 1 ? 'another file' : `${others} other files`} in its folder are deleted.`
            : `“${title}” and its comments are deleted.`}
        </p>
        {error && (
          <p className="pv-error" role="alert">
            {error}
          </p>
        )}
        <footer className="pref-actions">
          <Button variant="quiet" onClick={close}>
            Cancel
          </Button>
          <Button
            variant="danger"
            disabled={busy}
            onClick={() => {
              setBusy(true)
              remove().catch((err) => {
                setError(err instanceof Error ? err.message : 'Could not delete the task.')
                setBusy(false)
              })
            }}
          >
            Delete task
          </Button>
        </footer>
      </div>
    </Sheet>
  )
}
