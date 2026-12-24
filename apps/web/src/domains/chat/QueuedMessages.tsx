import { useLayoutEffect, useRef, useState } from 'react'
import { ArrowBendDownLeftIcon, PaperclipIcon, PencilSimpleIcon, XIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import type { QueuedMessage } from '../../api'
import { splitAttachments } from './attachmentLinks'

/**
 * Which row shows its whole text; the others are one cut line each. The last one, until the user
 * presses another, and again when a new message joins the queue.
 */
function openRow(items: QueuedMessage[], pressed: { id: string; last: string } | undefined) {
  const last = items[items.length - 1].id
  return pressed?.last === last && items.some((item) => item.id === pressed.id) ? pressed.id : last
}

/** Messages waiting for the agent to finish, just above the composer. */
export function QueuedMessages({
  items,
  agentName,
  paused,
  sending,
  sendAllNow,
  edit,
  remove,
}: {
  items: QueuedMessage[]
  agentName: string
  paused: boolean
  /** The messages being sent now, which can no longer change. */
  sending: string[]
  /** Stops the agent if it works, and sends every queued message as one. */
  sendAllNow: () => void
  edit: (item: QueuedMessage) => void
  remove: (item: QueuedMessage) => void
}) {
  const [pressed, setPressed] = useState<{ id: string; last: string }>()
  const list = useRef<HTMLUListElement>(null)
  const opened = useRef<HTMLDivElement>(null)
  /** True when the row was opened from the keyboard: the focus goes with it. */
  const focusOpened = useRef(false)
  const open = items.length ? openRow(items, pressed) : undefined

  // The open row is whole in view, in a list too long to show every row.
  useLayoutEffect(() => {
    const box = list.current?.getBoundingClientRect()
    const row = opened.current?.closest('li')?.getBoundingClientRect()
    if (!list.current || !box || !row) return
    if (row.bottom > box.bottom) list.current.scrollTop += row.bottom - box.bottom
    else if (row.top < box.top) list.current.scrollTop -= box.top - row.top
    if (focusOpened.current) opened.current?.focus({ preventScroll: true })
    focusOpened.current = false
  }, [open, items.length])

  if (!items.length) return null
  const count = items.length
  return (
    <section
      className="pv-queue"
      aria-label="Queued messages"
      // A press on a button leaves the focus, and the caret, in the message box.
      onMouseDown={(event) => {
        if ((event.target as Element).closest('button')) event.preventDefault()
      }}
    >
      <div className="pv-queue-caption">
        {paused ? (
          <>
            Queue paused <span>·</span>{' '}
            <Button variant="link" onClick={sendAllNow}>
              {count === 1 ? 'Send now' : `Send all ${count} as one message`}
            </Button>
          </>
        ) : count === 1 ? (
          `Queued · sends when ${agentName} is done`
        ) : (
          `${count} queued · sent as one message when ${agentName} is done`
        )}
      </div>
      <ul ref={list}>
        {items.map((item, index) => {
          // The text of a waiting message names its files, as a sent one does.
          const { text, names } = splitAttachments(item.text)
          const files = names.length
          const busy = sending.includes(item.id)
          const shown = text || (files ? 'Files only' : '')
          const fileCount = files === 1 ? '1 file' : `${files} files`
          return (
            <li key={item.id} aria-busy={busy}>
              {item.id === open ? (
                // Up to three lines; a longer one scrolls, by finger, wheel or arrow keys.
                <div className="pv-queue-text" data-open ref={opened} tabIndex={0}>
                  {shown}
                </div>
              ) : (
                <Button
                  className="pv-queue-text"
                  aria-expanded={false}
                  title="Show the whole message"
                  onClick={(event) => {
                    focusOpened.current = document.activeElement === event.currentTarget
                    setPressed({ id: item.id, last: items[count - 1].id })
                  }}
                >
                  {shown}
                </Button>
              )}
              {files > 0 && (
                <span className="pv-queue-files" role="img" aria-label={fileCount} title={fileCount}>
                  <PaperclipIcon size={13} />
                  {files}
                </span>
              )}
              <span className="pv-queue-actions">
                {index === count - 1 && (
                  <Button
                    className="pv-queue-send"
                    title={count === 1 ? 'Send now' : `Send all ${count} now, as one message`}
                    aria-label="Send all queued messages now"
                    disabled={busy}
                    onClick={sendAllNow}
                  >
                    <ArrowBendDownLeftIcon size={16} weight="bold" />
                  </Button>
                )}
                <Button
                  title="Edit"
                  aria-label={`Edit queued message: ${text}`}
                  disabled={busy}
                  onClick={() => edit(item)}
                >
                  <PencilSimpleIcon size={16} />
                </Button>
                <Button
                  title="Remove"
                  aria-label={`Remove queued message: ${text}`}
                  disabled={busy}
                  onClick={() => remove(item)}
                >
                  <XIcon size={16} />
                </Button>
              </span>
            </li>
          )
        })}
      </ul>
    </section>
  )
}
