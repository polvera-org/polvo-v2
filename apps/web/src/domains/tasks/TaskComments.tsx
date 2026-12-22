import { ArrowUpIcon, CircleNotchIcon, UserIcon } from '@phosphor-icons/react'
import { useRef, useState } from 'react'
import { commentOnTask } from '../../api'
import { Avatar } from '../../shared/Avatar'
import type { Agent, Doc, Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Textarea } from '../../ui/Input'
import { MarkdownDocument } from '../plans/PlanDocument'
import { age } from '../workspace/sidebarShared'
import { readComments } from './readComments'
import { messageOf } from './useTasks'

/** What the owner and the agents said about a task, oldest first. */
export function TaskComments({
  doc,
  agents,
  docs,
  open,
}: {
  doc: Doc
  agents: Agent[]
  docs: Doc[]
  open: Open
}) {
  const comments = readComments(doc.text)
  if (doc.binary)
    return (
      <p className="pv-error task-error" role="alert">
        The comments cannot be shown: {doc.path} is damaged or too large.
      </p>
    )
  if (!comments.length) return null
  return (
    <section className="task-comments" aria-label="Comments">
      {comments.map((comment, i) => {
        if ('raw' in comment)
          return (
            <pre key={i} className="task-comment-raw">
              {comment.raw}
            </pre>
          )
        const agent = agents.find(({ id }) => id === comment.by)
        return (
          <article key={i} className="task-comment">
            {agent ? (
              <Avatar agent={agent} size={28} />
            ) : (
              <span className="task-comment-by">
                <UserIcon size={16} />
              </span>
            )}
            <div>
              <header>
                <strong>{comment.by === 'owner' ? 'You' : (agent?.name ?? comment.by)}</strong>
                {comment.at && (
                  <time dateTime={comment.at} title={new Date(comment.at).toLocaleString()}>
                    {age(Date.parse(comment.at))}
                  </time>
                )}
              </header>
              <div className="md-doc pv-content-markdown">
                {/* The empty line keeps a `---` at the start from being read as properties. */}
                <MarkdownDocument doc={{ ...doc, text: `\n${comment.text}` }} agents={agents} docs={docs} open={open} />
              </div>
            </div>
          </article>
        )
      })}
    </section>
  )
}

/** Writes a comment. The text stays until the server has it. */
export function CommentForm({
  spaceId,
  task,
  text,
  setText,
  saved,
  sent,
}: {
  spaceId: string
  task: string
  text: string
  setText: (text: string) => void
  /** Forgets the text, unless it changed since. */
  saved: (text: string) => void
  /** Shows the new comment. */
  sent: () => Promise<void>
}) {
  const field = useRef<HTMLTextAreaElement>(null)
  const [sending, setSending] = useState(false)
  const [error, setError] = useState<string | null>(null)

  async function send() {
    if (sending || !text.trim()) return
    setSending(true)
    setError(null)
    try {
      await commentOnTask(spaceId, task, text)
      saved(text)
      await sent()
    } catch (err) {
      setError(`Not saved. ${messageOf(err)}`)
    }
    setSending(false)
  }

  return (
    <div className="pv-content-compose-area">
      {error && (
        <div className="pv-error" role="alert">
          {error}
        </div>
      )}
      <form
        className="pv-content-compose task-compose"
        data-filled={text ? true : undefined}
        onSubmit={(event) => {
          event.preventDefault()
          void send()
        }}
      >
        <Textarea
          bare
          ref={field}
          rows={1}
          readOnly={sending}
          value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== 'Enter' || !(event.metaKey || event.ctrlKey)) return
            event.preventDefault()
            void send()
          }}
          placeholder="Add a comment…"
          aria-label="Add a comment"
        />
        <Button
          type="submit"
          className="pv-content-send"
          // The keyboard of a phone stays open, so the button does not move from under the finger.
          onMouseDown={(event) => event.preventDefault()}
          disabled={sending || !text.trim()}
          title="Comment (⌘ or Ctrl Enter)"
          aria-label="Comment"
          aria-busy={sending}
        >
          {sending ? <CircleNotchIcon size={17} /> : <ArrowUpIcon size={17} weight="bold" />}
        </Button>
      </form>
    </div>
  )
}
