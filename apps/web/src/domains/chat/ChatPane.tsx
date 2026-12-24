import { useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import type { FormEvent, KeyboardEvent } from 'react'
import { ArrowDownIcon, UploadSimpleIcon } from '@phosphor-icons/react'
import { attachFile, useThread, type SpaceInfo, type ThreadInfo } from '../../api'
import type { Agent } from '../../shared/model'
import { useFileDrop } from '../../shared/useFileDrop'
import { ChatPaneCompose } from './ChatPaneCompose'
import { ChatPaneScroll } from './ChatPaneScroll'
import type { Team } from './Delegations'
import { withAttachments } from './attachmentLinks'
import {
  isQueuePaused,
  mergeQueued,
  queuedIn,
  releasingRun,
  sentAfterRun,
  takeNext,
  useMessageQueue,
  type QueuedMessage,
} from './messageQueue'
import { QueuedMessages } from './QueuedMessages'
import { useAttachments } from './useAttachments'
import { Button } from '../../ui/Button'
import './chat.css'

export function ChatPane({
  agent,
  space,
  thread,
  team,
}: {
  agent: Agent
  space: SpaceInfo
  thread: ThreadInfo
  team: Team
}) {
  const { state, activeRunId, isSending, isCancelling, setDraft, send, cancel, clearError, loadOlder, reload } =
    useThread(space.id, thread.id)
  const { files, add, remove } = useAttachments(thread.id)
  const queue = useMessageQueue(thread.id)
  const [sendingQueued, setSendingQueued] = useState<number[]>([])
  const [queueFailed, setQueueFailed] = useState(false)
  // The user asked to send the whole queue now: it goes once the agent has stopped.
  const [sendAll, setSendAll] = useState(false)
  const atBottom = useRef(true)
  // Scrolled up by more than half a screen: a button leads back to the newest message.
  const [far, setFar] = useState(false)
  const scroll = useRef<HTMLDivElement>(null)
  const input = useRef<HTMLTextAreaElement>(null)
  const newest = useRef('')

  const { dropping, onDrag } = useFileDrop((files) => {
    add(files)
    input.current?.focus()
  })
  // A chat that was opened with a text only waits for Enter. A touch screen would open its keyboard.
  useEffect(() => {
    if (!state.draft || document.activeElement !== document.body || matchMedia('(pointer: coarse)').matches) return
    input.current?.focus()
    input.current?.setSelectionRange(state.draft.length, state.draft.length)
  }, [])

  const activeRun = activeRunId ? state.runs.find((r) => r.id === activeRunId) : undefined
  const isBusy = Boolean(activeRunId) || isSending

  useEffect(() => {
    // Only what is new at the end brings the reader down, not older messages above.
    const last = state.messages.at(-1)
    const sig = `${last?.id} ${last?.text.length}`
    if (sig !== newest.current && scroll.current) scroll.current.scrollTop = scroll.current.scrollHeight
    newest.current = sig
  }, [state.messages])

  // Messages rise as they arrive. Those that were there when the chat opened are just there: by now they are laid out.
  useEffect(() => {
    if (state.status === 'connected') scroll.current?.setAttribute('data-open', '')
  }, [state.status])

  // When the chat changes size, as when a message is queued or a sidebar slides, the newest
  // message stays in view.
  useEffect(() => {
    const box = scroll.current
    if (!box) return
    let size = ''
    const measure = () => {
      const { width, height } = box.getBoundingClientRect()
      return `${width} ${height}`
    }
    const onScroll = () => {
      // While the pane slides, the next size is here before `resized` has put the chat back at
      // the bottom. That is not the reader leaving it.
      if (measure() !== size) return
      const below = box.scrollHeight - box.scrollTop - box.clientHeight
      atBottom.current = below < 24
      setFar(below > box.clientHeight / 2)
    }
    const resized = new ResizeObserver(() => {
      size = measure()
      if (atBottom.current) box.scrollTop = box.scrollHeight
    })
    box.addEventListener('scroll', onScroll)
    resized.observe(box)
    return () => {
      box.removeEventListener('scroll', onScroll)
      resized.disconnect()
    }
  }, [])

  /** Puts the older messages above the ones on screen, which stay where the reader sees them. */
  function showOlder() {
    void loadOlder((show) => {
      const box = scroll.current
      if (!box) return show()
      const { scrollHeight, scrollTop } = box
      flushSync(show)
      // Not every browser keeps the place itself when the page grows above it.
      box.scrollTop = scrollTop + box.scrollHeight - scrollHeight
    })
  }

  const releasedBy = sendAll ? null : releasingRun(thread.id, state.runs, isBusy)
  useEffect(() => {
    if (releasedBy) void sendQueued(releasedBy)
  }, [releasedBy])

  useEffect(() => {
    if (sendAll && !isBusy) void sendQueuedAll()
  }, [sendAll, isBusy])

  /**
   * Sends a message with its files uploaded first.
   * It is the message after the last finished run, so that run lets no queued message go:
   * its own run is not known yet when the send is acknowledged.
   */
  async function deliver(text: string, attached: File[]) {
    const after = state.runs.at(-1)?.id
    const sent = await send(text, async (body) => {
      const links = await Promise.all(attached.map((file) => attachFile(space.id, thread.id, file)))
      return withAttachments(body, links)
    })
    if (sent && after) sentAfterRun(thread.id, after)
    return sent
  }

  /** Sends the next queued message, after `run` ended or because the user asked. */
  async function sendQueued(run?: string) {
    const next = takeNext(thread.id, run)
    if (!next) return
    setSendingQueued([next.id])
    const sent = await deliver(next.text, next.files)
    if (sent) queue.remove(next.id)
    // The error shows above; the message stays first until the user sends or edits it.
    setQueueFailed(!sent)
    setSendingQueued([])
  }

  /** Stops the agent if it works, then sends every queued message as one. */
  function sendAllNow() {
    setSendAll(true)
    if (activeRunId) void cancel(activeRunId)
  }

  async function sendQueuedAll() {
    setSendAll(false)
    const items = queuedIn(thread.id)
    if (!items.length) return
    const { text, files: attached } = mergeQueued(items)
    setSendingQueued(items.map((item) => item.id))
    const sent = await deliver(text, attached)
    if (sent) for (const item of items) queue.remove(item.id)
    setQueueFailed(!sent)
    setSendingQueued([])
  }

  function editQueued(item: QueuedMessage) {
    queue.remove(item.id)
    setDraft([item.text, state.draft.trim()].filter(Boolean).join('\n\n'))
    add(item.files)
    input.current?.focus()
  }

  async function onSubmit(event?: FormEvent) {
    event?.preventDefault()
    const text = state.draft.trim()
    // A message is on its way: a second Enter would send or queue it again.
    if (isSending || (!text && !files.length)) return
    if (isBusy) {
      // The agent is busy: the message waits above the composer.
      queue.add(text, files)
    } else if (!(await deliver(text, files))) {
      return
    }
    setDraft('')
    remove(files)
    input.current?.focus()
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    // On a touch screen Return adds a line, and the send button sends.
    if (matchMedia('(pointer: coarse)').matches) return
    if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return
    event.preventDefault()
    // Cmd or Ctrl + Enter: what is written joins the queue, and the whole queue goes now.
    if ((event.metaKey || event.ctrlKey) && (isBusy || queue.items.length)) {
      const text = state.draft.trim()
      if (text || files.length) {
        queue.add(text, files)
        setDraft('')
        remove(files)
      }
      sendAllNow()
      return
    }
    void onSubmit()
  }

  const lost =
    state.status === 'reconnecting' ? 'Reconnecting…' : state.status === 'error' ? 'Disconnected' : null

  return (
    <section
      className="pv-content"
      data-status={state.status}
      aria-label={`Chat with ${agent.name}`}
      onDragEnter={onDrag}
      onDragOver={onDrag}
      onDragLeave={onDrag}
      onDrop={onDrag}
    >
      {dropping && (
        <div className="pv-drop-files">
          <UploadSimpleIcon size={22} />
          Drop files for {agent.name}
        </div>
      )}
      {lost && (
        <span className="pv-status" role="status">
          <span className="pv-dot" />
          {lost}
        </span>
      )}
      <ChatPaneScroll
        agent={agent}
        space={space}
        thread={thread}
        state={state}
        activeRun={activeRun}
        activeRunId={activeRunId ?? null}
        team={team}
        scroll={scroll}
        showOlder={showOlder}
        reload={reload}
        suggest={(prompt) => {
          setDraft(prompt)
          input.current?.focus()
        }}
      />
      {far && (
        <div className="pv-to-newest">
          <Button
            aria-label="Go to the newest message"
            onClick={() => scroll.current?.scrollTo({ top: scroll.current.scrollHeight, behavior: 'smooth' })}
          >
            <ArrowDownIcon size={18} />
          </Button>
        </div>
      )}
      <ChatPaneCompose
        agent={agent}
        spaceId={space.id}
        agentName={agent.name}
        draft={state.draft}
        setDraft={setDraft}
        files={files}
        addFiles={add}
        removeFiles={remove}
        isSending={isSending}
        error={state.error}
        clearError={clearError}
        activeRunId={activeRunId}
        activeRunStatus={activeRun?.status}
        isBusy={isBusy}
        isCancelling={isCancelling}
        cancel={cancel}
        onSubmit={onSubmit}
        onKeyDown={onKeyDown}
        input={input}
        queueing={queue.items.length > 0}
        queued={
          <QueuedMessages
            items={queue.items}
            agentName={agent.name}
            paused={queueFailed || isQueuePaused(thread.id, state.runs, isBusy)}
            sending={sendingQueued}
            sendNext={() => void sendQueued()}
            sendAllNow={sendAllNow}
            edit={editQueued}
            remove={(item) => queue.remove(item.id)}
          />
        }
      />
    </section>
  )
}
