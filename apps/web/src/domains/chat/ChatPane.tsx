import { useEffect, useRef, useState } from 'react'
import type { DragEvent, FormEvent, KeyboardEvent } from 'react'
import { UploadSimpleIcon } from '@phosphor-icons/react'
import { attachFile, useThread, type SpaceInfo, type ThreadInfo } from '../../api'
import type { Agent } from '../../shared/model'
import { ChatPaneCompose } from './ChatPaneCompose'
import { ChatPaneScroll } from './ChatPaneScroll'
import { withAttachments } from './attachmentLinks'
import { isQueuePaused, releasingRun, takeNext, useMessageQueue, type QueuedMessage } from './messageQueue'
import { QueuedMessages } from './QueuedMessages'
import { useAttachments } from './useAttachments'
import './chat.css'

export function ChatPane({
  agent,
  space,
  thread,
  previewPlan,
}: {
  agent: Agent
  space: SpaceInfo
  thread: ThreadInfo
  previewPlan: (path: string) => void
}) {
  const { state, activeRunId, isSending, isCancelling, setDraft, send, cancel, clearError } =
    useThread(space.id, thread.id)
  const { files, add, remove } = useAttachments(thread.id)
  const queue = useMessageQueue(thread.id)
  const [sendingQueued, setSendingQueued] = useState<number | null>(null)
  const [queueFailed, setQueueFailed] = useState(false)
  const [dropping, setDropping] = useState(false)
  const scroll = useRef<HTMLDivElement>(null)
  const input = useRef<HTMLTextAreaElement>(null)
  const previousCount = useRef(0)

  const activeRun = activeRunId ? state.runs.find((r) => r.id === activeRunId) : undefined
  const isBusy = Boolean(activeRunId) || isSending

  useEffect(() => {
    const sig = state.messages.length + (state.messages.at(-1)?.text.length ?? 0)
    if (sig !== previousCount.current && scroll.current) scroll.current.scrollTop = scroll.current.scrollHeight
    previousCount.current = sig
  }, [state.messages])

  const releasedBy = releasingRun(thread.id, state.runs, isBusy)
  useEffect(() => {
    if (releasedBy) void sendQueued(releasedBy)
  }, [releasedBy])

  /** Sends a message with its files uploaded first. */
  function deliver(text: string, attached: File[]) {
    return send(text, async (body) => {
      const links = await Promise.all(attached.map((file) => attachFile(space.id, thread.id, file)))
      return withAttachments(body, links)
    })
  }

  /** Sends the next queued message, after `run` ended or because the user asked. */
  async function sendQueued(run?: string) {
    const next = takeNext(thread.id, run)
    if (!next) return
    setSendingQueued(next.id)
    const sent = await deliver(next.text, next.files)
    if (sent) queue.remove(next.id)
    // The error shows above; the message stays first until the user sends or edits it.
    setQueueFailed(!sent)
    setSendingQueued(null)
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
    if (!text && !files.length) return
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

  // Only files from outside: tabs, chats and files of the workspace have their own drag and drop.
  function onDrag(event: DragEvent) {
    if (!event.dataTransfer.types.includes('Files')) return
    event.preventDefault()
    event.stopPropagation()
    if (event.type === 'dragleave' && event.currentTarget.contains(event.relatedTarget as Node | null)) return
    setDropping(event.type === 'dragenter' || event.type === 'dragover')
    if (event.type !== 'drop') return
    add(event.dataTransfer.files)
    input.current?.focus()
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    // On a touch screen Return adds a line, and the send button sends.
    if (matchMedia('(pointer: coarse)').matches) return
    if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault()
      void onSubmit()
    }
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
        previewPlan={previewPlan}
        scroll={scroll}
        suggest={(prompt) => {
          setDraft(prompt)
          input.current?.focus()
        }}
      />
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
        queued={
          <QueuedMessages
            items={queue.items}
            agentName={agent.name}
            paused={queueFailed || isQueuePaused(thread.id, state.runs, isBusy)}
            sending={sendingQueued}
            sendNext={() => void sendQueued()}
            edit={editQueued}
            remove={(item) => queue.remove(item.id)}
          />
        }
      />
    </section>
  )
}
