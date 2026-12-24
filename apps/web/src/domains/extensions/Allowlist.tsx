import { useState } from 'react'
import { XIcon } from '@phosphor-icons/react'
import { allowSender, removeSender, setOpenToEveryone, type EventRules, type ExtensionInfo } from '../../api'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Switch } from '../../ui/Switch'
import { eventDraftOf, keepEventDraft } from './drafts'
import { When } from './ExtensionEvents'
import type { Rules } from './useEventRules'

/** How many refused senders show at first. The server keeps the last 50. */
const FEW = 5

/** Who may start work with an event: the senders on the list, or everyone. */
export function Allowlist({
  spaceId,
  extension: { id, title },
  events: { busy, change },
  rules,
}: {
  spaceId: string
  extension: ExtensionInfo
  events: Rules
  rules: EventRules
}) {
  const [sender, setSender] = useState(() => eventDraftOf(spaceId, id).sender ?? '')
  const [failure, setFailure] = useState<string>()
  const [all, showAll] = useState(false)
  const allowed = rules.senders.filter((s) => s.allowed)
  const refused = rules.senders.filter((s) => !s.allowed)
  const open = rules.open_to_everyone

  async function send(request: () => Promise<EventRules>) {
    setFailure(undefined)
    const failed = await change(request)
    setFailure(failed?.message)
    return !failed
  }
  const type = (text: string) => {
    setSender(text)
    keepEventDraft(spaceId, id, { sender: text })
  }
  async function add() {
    const added = await send(async () => {
      const next = await allowSender(spaceId, id, sender.trim())
      // Also when this page is gone by now.
      keepEventDraft(spaceId, id, { sender: '' })
      return next
    })
    if (added) setSender('')
  }

  return (
    <section className="stack pref-group">
      <h3 tabIndex={-1}>Who may start work</h3>
      <p>
        {open
          ? 'Everyone may. The list still counts for the events that always need it.'
          : 'Only the people on this list. Polvo ignores the events of everyone else.'}
      </p>
      {allowed.length ? (
        <ul className="event-senders" aria-label="People who may start work">
          {allowed.map((s) => (
            <li key={s.id}>
              <span className="pref-copy">
                <bdi>{s.id}</bdi>
              </span>
              <Button
                variant="tool"
                title="Remove"
                aria-label={`Remove ${s.id}`}
                disabled={busy}
                onClick={() => void send(() => removeSender(spaceId, id, s.id))}
              >
                <XIcon />
              </Button>
            </li>
          ))}
        </ul>
      ) : (
        <p>{open ? 'The list is empty.' : 'The list is empty, so nobody can start work yet.'}</p>
      )}
      <form
        className="event-add"
        onSubmit={(e) => {
          e.preventDefault()
          if (sender.trim() && !busy) void add()
        }}
      >
        <strong id="event-add">Add a person by ID</strong>
        <div className="event-add-row">
          <Input
            aria-labelledby="event-add"
            aria-describedby="event-add-hint"
            autoComplete="off"
            spellCheck={false}
            readOnly={busy}
            value={sender}
            onChange={(e) => type(e.target.value)}
          />
          <Button type="submit" variant="quiet" disabled={busy || !sender.trim()}>
            Add
          </Button>
        </div>
        <small id="event-add-hint">
          The ID that {title} gives them, not their name, because names can change. If you do not know it, let them
          write once: they then show up below, with an Allow button.
        </small>
      </form>
      {failure && (
        <p className="event-failure" role="alert">
          {failure}
        </p>
      )}
      <div className="event-note">
        <div className="pref-heading event-open">
          <strong id="event-open">Open to everyone</strong>
          <Switch
            aria-labelledby="event-open"
            aria-describedby="event-open-hint"
            checked={open}
            disabled={busy}
            change={(next) => void send(() => setOpenToEveryone(spaceId, id, next))}
          />
        </div>
        <p id="event-open-hint">
          Anyone who can write to your agents in {title} can start work, also people you do not know. Some events
          always need the list, such as a direct message or a channel shared with another company.
        </p>
      </div>
      {refused.length > 0 && (
        <div className="event-note">
          <strong>Refused lately</strong>
          <ul className="event-senders" aria-label="Refused lately">
            {(all ? refused : refused.slice(0, FEW)).map((s) => (
              <li key={s.id}>
                <span className="pref-copy">
                  <bdi>{s.id}</bdi>
                  {s.refused && (
                    <>
                      <q className="event-preview">{s.refused.preview}</q>
                      <small>
                        <code>{s.refused.event}</code> · <When at={s.refused.at} />
                      </small>
                    </>
                  )}
                </span>
                <Button
                  variant="quiet"
                  aria-label={`Allow ${s.id}`}
                  disabled={busy}
                  onClick={() => void send(() => allowSender(spaceId, id, s.id))}
                >
                  Allow
                </Button>
              </li>
            ))}
          </ul>
          {refused.length > FEW && !all && (
            <div>
              <Button variant="link" onClick={() => showAll(true)}>
                Show all {refused.length}
              </Button>
            </div>
          )}
        </div>
      )}
    </section>
  )
}
