import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import type { FormEvent, KeyboardEvent } from 'react'
import { ArrowDownIcon, UploadSimpleIcon } from '@phosphor-icons/react'
import { attachFile, useThread, type QueuedMessage, type SpaceInfo, type ThreadInfo } from '../../api'
import type { Agent } from '../../shared/model'
import { useFileDrop } from '../../shared/useFileDrop'
import { ChatPaneCompose } from './ChatPaneCompose'
import { ChatPaneScroll } from './ChatPaneScroll'
import type { Team } from './Delegations'
import { splitAttachments, uploaded, withAttachments } from './attachmentLinks'
import { isQueueHeld } from './isQueueHeld'
import { QueuedMessages } from './QueuedMessages'
import { StopTaskDialog } from './StopTaskDialog'
import { useAttachments, type ComposerFile } from './useAttachments'
import { useFollowEnd } from './useFollowEnd'
import { Button } from '../../ui/Button'
import { holdFocus } from '../../ui/holdFocus'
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
  const scroll = useRef<HTMLDivElement>(null)
  const end = useFollowEnd(scroll)
  /** Shows what was loaded. A reader at the end stays there, any other keeps the message on screen where it is. */
  const keepPlace = useCallback((show: () => void) => {
    const box = scroll.current
    if (!box) return show()
    const follow = end.atEnd.current
    const seen = [...box.querySelectorAll<HTMLElement>('[data-message]')].find(
      (el) => el.getBoundingClientRect().bottom > box.getBoundingClientRect().top,
    )
    const top = seen?.getBoundingClientRect().top ?? 0
    flushSync(show)
    if (follow) end.toEnd()
    // The page may have drawn the message anew, so it is found by its id.
    const now = seen && box.querySelector(`[data-message="${CSS.escape(seen.dataset.message!)}"]`)
    if (!follow && now) box.scrollTop += now.getBoundingClientRect().top - top
  }, [end.atEnd, end.toEnd])
  const {
    state,
    activeRunId,
    isSending,
    isCancelling,
    setDraft,
    send,
    sendQueued,
    takeQueued,
    cancel,
    clearError,
    loadOlder,
    reload,
  } = useThread(space.id, thread.id, keepPlace)
  const { files, add, remove } = useAttachments(thread.id)
  // The messages that the owner asked to send now. They stay until the stopped turn has ended.
  const [sendingQueued, setSendingQueued] = useState<string[]>([])
  // A page that lost the server cannot know that the stopped turn ended: after a restart the
  // server has forgotten the request, and the messages wait for the owner again.
  useEffect(() => {
    if (state.status !== 'connected') setSendingQueued([])
  }, [state.status])
  const input = useRef<HTMLTextAreaElement>(null)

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
  // Who loses the result if the turn is stopped. A turn that stops already has nothing to lose.
  const waits = activeRun?.status === 'cancelling' ? undefined : activeRun?.task
  // The turn that the owner is asked about stopping, and whether what waits is sent then. When it
  // ends, there is nothing to ask.
  const [asking, setAsking] = useState<{ run: string; sends: boolean }>()
  const asked = asking && asking.run === activeRunId ? waits : undefined
  const giver = space.threads.find((t) => t.id === asked?.from_thread_id)?.agent_id

  // Messages rise as they arrive. Those that were there when the chat opened are just there.
  useEffect(() => {
    const box = scroll.current
    if (state.status !== 'connected' || !box) return
    // Lays them out first: one that is styled for the first time after this would rise.
    box.getBoundingClientRect()
    box.setAttribute('data-open', '')
  }, [state.status])

  // "Try again" goes when it is pressed. The focus stays with what stands in its place: the words that say that it
  // loads, the button again, and at last a message, so that Tab goes on from there: the newest in sight, or after
  // older ones came in the first that begins in sight, where the reader is. Not the message box: a second Enter
  // would send what is in it.
  const loadFocus = useRef<HTMLButtonElement>(null)
  const olderFocus = useRef<HTMLButtonElement>(null)
  /** Which "Try again" was pressed, until its load has worked. */
  const retried = useRef<'chat' | 'older'>(undefined)
  function retry() {
    retried.current = 'chat'
    reload()
  }
  function retryOlder() {
    retried.current = 'older'
    loadOlder()
  }
  useLayoutEffect(() => {
    const what = retried.current
    if (!what) return
    const loaded =
      what === 'chat' ? state.status === 'connected' : state.older === 'more' || state.older === 'none'
    if (loaded) retried.current = undefined
    if (document.activeElement !== document.body) return
    const box = scroll.current
    const stand = (what === 'chat' ? loadFocus : olderFocus).current
    // The reader may have scrolled away from it meanwhile.
    if (stand || !box) return stand?.focus({ preventScroll: true })
    // After this commit: `keepPlace` has not put the reader back in place yet.
    queueMicrotask(() => {
      const { top, bottom } = box.getBoundingClientRect()
      const seen = [...box.querySelectorAll<HTMLElement>('[data-message]')].filter(
        (el) => el.getBoundingClientRect().top < bottom,
      )
      const first = what === 'older' && seen.find((el) => el.getBoundingClientRect().top >= top)
      holdFocus(first || (seen.at(-1) ?? box))
    })
  }, [state.status, state.older])

  /** The button goes when it is pressed, so a keyboard goes on from the newest message. */
  function goToNewest(button: HTMLButtonElement) {
    const box = scroll.current
    if (!box) return
    const focused = document.activeElement === button
    end.set(true)
    const smooth = !matchMedia('(prefers-reduced-motion: reduce)').matches
    box.scrollTo({ top: box.scrollHeight, behavior: smooth ? 'smooth' : 'auto' })
    if (focused) holdFocus([...box.querySelectorAll<HTMLElement>('[data-message]')].at(-1) ?? box)
  }

  /** The text for the agent: the files are uploaded first, and it names them. */
  async function withFiles(text: string, attached: ComposerFile[]) {
    const links = await Promise.all(
      attached.map((file) => (file instanceof File ? attachFile(space.id, thread.id, file) : file)),
    )
    return withAttachments(text, links)
  }

  /**
   * Sends all that waits now, and what is written too with `written`. That stops the agent: where
   * somebody else waits for its turn, the owner is asked first.
   */
  async function askToSendAllNow(written = false) {
    const more = written && Boolean(state.draft.trim() || files.length)
    // With nothing to send, the agent is not stopped.
    if (!waits || (!more && !state.queued.length)) return sendAllNow(written)
    // What is written waits with the rest, also if the answer is to keep waiting.
    if (more && !(await onSubmit())) return
    setAsking({ run: activeRunId!, sends: true })
  }

  /** Stops the agent: where somebody else waits for its turn, the owner is asked first. */
  function askToStop(run: string) {
    if (!waits) return void cancel(run)
    setAsking({ run, sends: false })
  }

  /**
   * Stops the agent if it works, and sends every queued message as one. With `written`, what is
   * in the composer joins them as the last.
   */
  async function sendAllNow(written = false) {
    const text = state.draft.trim()
    const more = written && Boolean(text || files.length)
    setSendingQueued(state.queued.map((item) => item.id))
    const failed = end.expect()
    if (!(await sendQueued(more ? () => withFiles(text, files) : undefined))) {
      // The error shows above; the messages wait as before.
      setSendingQueued([])
      failed()
      return
    }
    if (!more) return
    setDraft('')
    remove(files)
  }

  /** Takes a queued message back into the composer, with its files. */
  async function editQueued(item: QueuedMessage) {
    const taken = await takeQueued(item.id)
    if (!taken) return
    const { text, names } = splitAttachments(taken.text)
    // What was typed meanwhile stays, after it.
    const written = (input.current?.value ?? state.draft).trim()
    setDraft([text, written].filter(Boolean).join('\n\n'))
    add(names.map(uploaded))
    input.current?.focus()
  }

  async function onSubmit(event?: FormEvent) {
    event?.preventDefault()
    const text = state.draft.trim()
    // A message is on its way: a second Enter would send or queue it again.
    if (isSending || (!text && !files.length)) return false
    // Its sender wants to see their message, unless it only joins the queue. This is said before the server
    // answers: a reader who scrolls up meanwhile stays there.
    const failed = activeRunId ? end.look : end.expect()
    // The server sends it now, or keeps it above the composer while the agent works.
    if (!(await send(text, (body) => withFiles(body, files)))) {
      // Nothing was sent, so there is nothing new to see: the reader is wherever they are.
      failed()
      return false
    }
    setDraft('')
    remove(files)
    input.current?.focus()
    return true
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    // On a touch screen Return adds a line, and the send button sends.
    if (matchMedia('(pointer: coarse)').matches) return
    if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return
    event.preventDefault()
    // Cmd or Ctrl + Enter: what is written joins the queue, and the whole queue goes now.
    if ((event.metaKey || event.ctrlKey) && (isBusy || state.queued.length)) {
      void askToSendAllNow(true)
      return
    }
    void onSubmit()
  }

  const paused = isQueueHeld(state) && !state.queued.some((item) => sendingQueued.includes(item.id))

  // Until the first answer of the server, nobody knows whether the chat has messages. The chat itself says so then.
  const unknown = !state.messages.length && !activeRunId && !state.thread
  const failed = state.status === 'error' && !unknown
  const lost =
    state.status === 'reconnecting'
      ? 'Reconnecting…'
      : state.status === 'loading' && !unknown
        ? 'Loading the conversation…'
        : failed
          ? 'Some messages did not load'
          : null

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
          {failed ? (
            <>
              {lost}
              <Button variant="link" ref={loadFocus} onClick={retry}>
                Try again
              </Button>
            </>
          ) : (
            <span ref={loadFocus} tabIndex={-1}>
              {lost}
            </span>
          )}
        </span>
      )}
      <ChatPaneScroll
        agent={agent}
        space={space}
        thread={thread}
        state={state}
        activeRun={activeRun}
        activeRunId={activeRunId ?? null}
        unknown={unknown}
        team={team}
        scroll={scroll}
        loadOlder={loadOlder}
        reload={retry}
        loadFocus={loadFocus}
        retryOlder={retryOlder}
        olderFocus={olderFocus}
        suggest={(prompt) => {
          setDraft(prompt)
          input.current?.focus()
        }}
      />
      {end.away && (
        <div className="pv-to-newest">
          <Button
            aria-label="Go to the newest message"
            // A press leaves the focus in the message box, so a phone's keyboard stays and the tap is not lost.
            onMouseDown={(event) => event.preventDefault()}
            onClick={(event) => goToNewest(event.currentTarget)}
          >
            <ArrowDownIcon size={18} />
          </Button>
        </div>
      )}
      <ChatPaneCompose
        agent={agent}
        spaceId={space.id}
        threadId={thread.id}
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
        stop={askToStop}
        onSubmit={onSubmit}
        onKeyDown={onKeyDown}
        input={input}
        queueing={state.queued.length > 0}
        queued={
          <QueuedMessages
            items={state.queued}
            agentName={agent.name}
            paused={paused}
            sending={sendingQueued}
            sendAllNow={() => void askToSendAllNow()}
            edit={(item) => void editQueued(item)}
            remove={(item) => void takeQueued(item.id)}
          />
        }
      />
      {asking && asked && (
        <StopTaskDialog
          agentName={agent.name}
          giverName={team.agents.find((a) => a.id === giver)?.name}
          workflowStep={asked.workflow_step}
          sends={asking.sends}
          stop={() => {
            flushSync(() => setAsking(undefined))
            // The button that asked goes: a keyboard goes on from the message box.
            if (!matchMedia('(pointer: coarse)').matches) input.current?.focus()
            if (asking.sends) void sendAllNow()
            else void cancel(asking.run)
          }}
          close={() => setAsking(undefined)}
        />
      )}
    </section>
  )
}

/** Gives the focus to the chat or a message of it. */
