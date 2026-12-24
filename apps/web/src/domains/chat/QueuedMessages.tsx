import { ArrowBendDownLeftIcon, PencilSimpleIcon, XIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import type { QueuedMessage } from '../../api'
import { splitAttachments } from './attachmentLinks'

/** Messages waiting for the agent to finish, just above the composer. */
export function QueuedMessages({
  items,
  agentName,
  paused,
  sending,
  sendNext,
  sendAllNow,
  edit,
  remove,
}: {
  items: QueuedMessage[]
  agentName: string
  paused: boolean
  /** The messages being sent now, which can no longer change. */
  sending: string[]
  sendNext: () => void
  /** Stops the agent and sends every queued message as one. */
  sendAllNow: () => void
  edit: (item: QueuedMessage) => void
  remove: (item: QueuedMessage) => void
}) {
  if (!items.length) return null
  return (
    <section className="pv-queue" aria-label="Queued messages">
      <div className="pv-queue-caption">
        {paused ? (
          <>
            Queue paused{' '}
            <span>·</span>{' '}
            <Button variant="link" onClick={sendNext}>
              Send next
            </Button>
          </>
        ) : (
          `Queued · sends when ${agentName} is done`
        )}
      </div>
      <ul>
        {items.map((item, index) => {
          // The text of a waiting message names its files, as a sent one does.
          const { text, names } = splitAttachments(item.text)
          const files = names.length
          const busy = sending.includes(item.id)
          return (
            <li key={item.id} aria-busy={busy}>
              <span className="pv-queue-text" title={text}>
                {text || (files ? 'Files only' : '')}
              </span>
              {files > 0 && (
                <span className="pv-queue-files">
                  {files} {files === 1 ? 'file' : 'files'}
                </span>
              )}
              {index === items.length - 1 && (
                <Button
                  title="Send now"
                  aria-label="Send all queued messages now"
                  disabled={busy}
                  onClick={sendAllNow}
                >
                  <ArrowBendDownLeftIcon size={12} />
                </Button>
              )}
              <Button
                title="Edit"
                aria-label={`Edit queued message: ${text}`}
                disabled={busy}
                onClick={() => edit(item)}
              >
                <PencilSimpleIcon size={12} />
              </Button>
              <Button
                title="Remove"
                aria-label={`Remove queued message: ${text}`}
                disabled={busy}
                onClick={() => remove(item)}
              >
                <XIcon size={12} />
              </Button>
            </li>
          )
        })}
      </ul>
    </section>
  )
}
