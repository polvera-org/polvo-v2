import { useLayoutEffect, useRef, useState, type RefObject } from 'react'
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

/** As much of a list or of a text as fades out where more of it is hidden, in px. The CSS has the same. */
const FADE = 20

/**
 * Which ends of a scrolling box hide more of it, as the value of `data-hidden`: those ends fade
 * out. Measured again when `content` changes, and when the box scrolls or changes its size.
 */
function useHiddenEnds(box: RefObject<HTMLElement | null>, content: unknown) {
  const [hidden, setHidden] = useState<'above' | 'below' | 'above below'>()
  useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const measure = () => {
      const above = el.scrollTop > 1
      const below = el.scrollHeight - el.clientHeight - el.scrollTop > 1
      setHidden(above && below ? 'above below' : above ? 'above' : below ? 'below' : undefined)
    }
    measure()
    el.addEventListener('scroll', measure, { passive: true })
    const resized = new ResizeObserver(measure)
    resized.observe(el)
    return () => {
      el.removeEventListener('scroll', measure)
      resized.disconnect()
    }
  }, [box, content])
  return hidden
}

/** A message as part of the name of a button: its start tells it from the others. */
function startOf(text: string) {
  return text.length > 80 ? `${text.slice(0, 80).trimEnd()}…` : text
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

  // The open row is whole in view, clear of the ends that fade, in a list too long to show every
  // row. Also after the list changed its size: a phone was turned, or its keyboard came up.
  useLayoutEffect(() => {
    const rows = list.current
    if (!rows) return
    const show = () => {
      const box = rows.getBoundingClientRect()
      const row = opened.current?.closest('li')?.getBoundingClientRect()
      if (!row) return
      if (row.bottom > box.bottom - FADE) rows.scrollTop += row.bottom - box.bottom + FADE
      else if (row.top < box.top + FADE) rows.scrollTop -= box.top + FADE - row.top
    }
    show()
    if (focusOpened.current) opened.current?.focus({ preventScroll: true })
    focusOpened.current = false
    const resized = new ResizeObserver(show)
    resized.observe(rows)
    return () => resized.disconnect()
  }, [open, items.length])
  // After the effect above, which scrolls the list.
  const rowsHidden = useHiddenEnds(list, items)
  const textHidden = useHiddenEnds(opened, `${open}\n${items.find((item) => item.id === open)?.text}`)

  if (!items.length) return null
  const count = items.length
  const offered = items.filter((item) => item.offered).length
  return (
    <section
      className="pv-queue"
      aria-label="Queued messages"
      // A press here leaves the focus, and the caret, in the message box: on a phone the keyboard
      // stays. Edit is the way to the text of a message, so it is not selected here.
      onMouseDown={(event) => event.preventDefault()}
    >
      <div className="pv-queue-caption">
        {paused ? (
          <>
            Queue paused <span>·</span>{' '}
            <Button variant="link" onClick={sendAllNow}>
              {count === 1 ? 'Send now' : `Send all ${count} as one message`}
            </Button>
          </>
        ) : offered ? (
          `${agentName} is taking ${count === 1 ? 'this message' : offered === count ? 'these messages' : `${offered} of ${count} messages`} now…`
        ) : count === 1 ? (
          `Queued · sends when ${agentName} is ready`
        ) : (
          `${count} queued · sent as one message when ${agentName} is ready`
        )}
      </div>
      <ul ref={list} data-hidden={rowsHidden}>
        {items.map((item) => {
          // The text of a waiting message names its files, as a sent one does.
          const { text, names } = splitAttachments(item.text)
          const files = names.length
          const busy = sending.includes(item.id)
          // The agent may already have it. Send now still works: it stops the agent first.
          const taking = !busy && item.offered
          const takingTitle = `${agentName} is taking this message now. Stop ${agentName} to take it back`
          const shown = text || (files ? 'Files only' : '')
          const fileCount = files === 1 ? '1 file' : `${files} files`
          const name = startOf(shown)
          return (
            <li key={item.id} aria-busy={busy}>
              {item.id === open ? (
                // Up to three lines; a longer one scrolls, by finger, wheel or arrow keys, and only
                // then is it a stop of the Tab key.
                <div
                  className="pv-queue-text"
                  data-open
                  data-hidden={textHidden}
                  ref={opened}
                  tabIndex={textHidden ? 0 : -1}
                  {...(textHidden && { role: 'group', 'aria-label': 'Queued message' })}
                >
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
                {/* On the open row, which the list keeps in view. */}
                {item.id === open && (
                  <Button
                    className="pv-queue-send"
                    title={count === 1 ? 'Send now' : `Send all ${count} now, as one message`}
                    aria-label={count === 1 ? 'Send queued message now' : `Send all ${count} queued messages now`}
                    disabled={busy}
                    onClick={sendAllNow}
                  >
                    <ArrowBendDownLeftIcon size={16} weight="bold" />
                  </Button>
                )}
                <Button
                  title={taking ? takingTitle : 'Edit'}
                  aria-label={`Edit queued message: ${name}`}
                  disabled={busy || taking}
                  onClick={() => edit(item)}
                >
                  <PencilSimpleIcon size={16} />
                </Button>
                <Button
                  title={taking ? takingTitle : 'Remove'}
                  aria-label={`Remove queued message: ${name}`}
                  disabled={busy || taking}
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
