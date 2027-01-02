import { useEffect, useRef, useState, type RefObject } from 'react'
import { XIcon } from '@phosphor-icons/react'
import { allowSender, removeSender, setOpenToEveryone, type EventRules, type ExtensionInfo } from '../../api'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Switch } from '../../ui/Switch'
import { fadeIn } from '../../ui/enter'
import { eventDraftOf, keepEventDraft } from './drafts'
import { When } from './When'
import type { Rules } from './useEventRules'
import { useRowsInPlace } from './useRowsInPlace'

/** How many refused senders show at first. The server keeps the last 50. */
const FEW = 5

/** Who may start work with an event: the senders on the list, or everyone. */
export function Allowlist({
  spaceId,
  extension: { id, title },
  events: { busy, change },
  rules,
  lately,
}: {
  spaceId: string
  extension: ExtensionInfo
  events: Rules
  rules: EventRules
  /** The heading of the refused senders, which the page leads to. */
  lately: RefObject<HTMLElement | null>
}) {
  const [sender, setSender] = useState(() => eventDraftOf(spaceId, id).sender ?? '')
  const [failure, setFailure] = useState<{ text: string; refused: boolean }>()
  const [all, showAll] = useState(false)
  const [asking, ask] = useState(false)
  const toggle = useRef<HTMLButtonElement>(null)
  const allowed = rules.senders.filter((s) => s.allowed)
  // The newest first, but strangers write these rows while the owner reads them.
  const { shown: refused, list: strangers, hits } = useRowsInPlace(rules.senders.filter((s) => !s.allowed), busy)
  const open = rules.open_to_everyone
  // The one whose Allow did not count, because the row had just moved. It says so for a moment.
  const [moved, setMoved] = useState<string>()
  useEffect(() => {
    if (!moved) return
    const over = setTimeout(() => setMoved(undefined), 4000)
    return () => clearTimeout(over)
  }, [moved])

  /** `row`: of one of the refused senders, so what went wrong shows with them, and the focus stays there. */
  async function send(request: () => Promise<EventRules>, row?: number) {
    setFailure(undefined)
    setMoved(undefined)
    // The next one has moved up into the row. After the last one, the heading.
    const next = () => strangers.ref.current?.children[row!]?.querySelector('button') ?? lately.current
    const failed = await change(request, row === undefined ? undefined : next)
    setFailure(failed && { text: failed.message, refused: row !== undefined })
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

  // The question goes away with its buttons, so the focus goes back to the switch first.
  const answered = () => {
    toggle.current?.focus()
    ask(false)
  }

  return (
    <section className="stack pref-group">
      <h3 tabIndex={-1}>Who may start work</h3>
      <p>
        {open
          ? `Everyone who can send an event through ${title}, on this list or not.`
          : 'Only the people on this list. Polvo ignores the events of everyone else.'}
      </p>
      <strong>On the list</strong>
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
        <p>{open ? 'Nobody yet.' : 'Nobody yet, so nobody can start work.'}</p>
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
      {failure && !failure.refused && <Failure text={failure.text} />}
      <div className="event-note">
        <div className="pref-heading event-open">
          <strong id="event-open">Open to everyone</strong>
          <Switch
            ref={toggle}
            aria-labelledby="event-open"
            aria-describedby="event-open-hint"
            checked={open}
            disabled={busy}
            change={(next) => (next ? ask(!asking) : void send(() => setOpenToEveryone(spaceId, id, false)))}
          />
        </div>
        <p id="event-open-hint">
          {open
            ? `Now anyone who can send an event through ${title} can start work, also people you do not know. Switched off, only the people on the list can.`
            : `Now only the people on the list can start work. Switched on, anyone who can send an event through ${title} can, also people you do not know.`}{' '}
          Some events need the list in any case: {title} decides which.
        </p>
        {asking && !open && (
          <div
            className="event-ask"
            role="group"
            aria-labelledby="event-ask"
            aria-describedby="event-ask-hint"
            ref={fadeIn}
            onKeyDown={(e) => {
              if (e.key === 'Escape') answered()
            }}
          >
            <strong id="event-ask">Let everyone start work?</strong>
            <p id="event-ask-hint">
              Strangers can then start every workflow that is on, and talk its agents into anything they are able to
              do. Switching it off later does not undo what they did.
            </p>
            <div className="event-buttons">
              <Button variant="quiet" autoFocus onClick={answered}>
                Cancel
              </Button>
              <Button
                variant="danger"
                disabled={busy}
                onClick={() => {
                  answered()
                  void send(() => setOpenToEveryone(spaceId, id, true))
                }}
              >
                Open to everyone
              </Button>
            </div>
          </div>
        )}
      </div>
      <div className="event-note event-lately">
        <strong ref={lately} tabIndex={-1}>
          Refused lately
        </strong>
        {refused.length ? (
          <>
          <p id="event-refused">
            They were not on the list, so their event started nothing. Allow puts a person on the list: from then on
            they can start every workflow that is on. The refused message stays refused. What it says is no proof of
            who sent it, so check the ID in {title}.
          </p>
          {failure?.refused && <Failure text={failure.text} />}
          <ul {...strangers} className="event-senders" aria-label="Refused lately">
            {(all ? refused : refused.slice(0, FEW)).map((s, row) => (
              <li key={s.id}>
                <span className="pref-copy">
                  <bdi>{s.id}</bdi>
                  {s.refused && <q className="event-preview">{s.refused.preview}</q>}
                  {moved === s.id ? (
                    // In the place of the line below, so that no row moves again.
                    <small role="status" ref={fadeIn}>
                      The list just moved. Press Allow again.
                    </small>
                  ) : (
                    s.refused && (
                      <small>
                        <code>{s.refused.event}</code> · <When at={s.refused.at} />
                      </small>
                    )
                  )}
                </span>
                <Button
                  variant="quiet"
                  aria-label={`Allow ${s.id}`}
                  aria-describedby="event-refused"
                  disabled={busy}
                  // The focus goes on to the next stranger: a key that is held down allows one, not all.
                  onKeyDown={(e) => {
                    if (e.repeat && e.key === 'Enter') e.preventDefault()
                  }}
                  onClick={(e) => {
                    if (hits(s.id, e)) void send(() => allowSender(spaceId, id, s.id), row)
                    else setMoved(s.id)
                  }}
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
          </>
        ) : (
          <p>Nobody yet. Whoever is refused because they are not on the list shows here, with an Allow button.</p>
        )}
      </div>
    </section>
  )
}

const Failure = ({ text }: { text: string }) => (
  <p className="event-failure" role="alert">
    {text}
  </p>
)
