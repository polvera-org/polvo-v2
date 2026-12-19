import { useEffect, useRef } from 'react'
import type { FormEvent, KeyboardEvent } from 'react'
import { useLiveThread } from '../../api'
import type { LiveChatPaneProps } from './LiveChatPane.types'
import { LiveChatTranscript } from './LiveChatTranscript'
import { LiveChatPaneCompose } from './LiveChatPaneCompose'

export function LiveChatPaneBody({ agent, space, thread, header }: LiveChatPaneProps) {
  const { state, activeRunId, isSending, isCancelling, setDraft, send, cancel, clearError } =
    useLiveThread(space.id, thread.id)
  const scroll = useRef<HTMLDivElement>(null)
  const input = useRef<HTMLTextAreaElement>(null)
  const previousCount = useRef(0)

  const latestRun = state.runs.at(-1)
  const activeRun = activeRunId ? state.runs.find((r) => r.id === activeRunId) : undefined
  const isBusy = Boolean(activeRunId) || isSending

  useEffect(() => {
    const sig = state.messages.length + (state.messages.at(-1)?.text.length ?? 0)
    if (sig !== previousCount.current && scroll.current) scroll.current.scrollTop = scroll.current.scrollHeight
    previousCount.current = sig
  }, [state.messages])

  async function onSubmit(event?: FormEvent) {
    event?.preventDefault()
    if (isBusy || !state.draft.trim()) return
    const ok = await send()
    if (ok) input.current?.focus()
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault()
      void onSubmit()
    }
  }

  const statusLabel =
    state.status === 'connected'
      ? 'Live'
      : state.status === 'reconnecting'
        ? 'Reconnecting…'
        : state.status === 'loading'
          ? 'Connecting…'
          : state.status === 'error'
            ? 'Disconnected'
            : 'Idle'

  return (
    <section className="pv-content" aria-label={`Chat with ${agent.name}`}>
      {header(
        <span
          className="pv-live-status"
          data-status={state.status}
          title={`${space.name} · cursor ${state.cursor}`}
        >
          <span className="pv-live-dot" />
          {statusLabel}
        </span>,
      )}
      <div className="pv-content-scroll" ref={scroll}>
        {!state.messages.length && !activeRunId ? (
          <div className="pv-content-empty">
            <strong>Connected to {space.name}</strong>
            <span>Send a message to start a live run on {thread.title}.</span>
          </div>
        ) : (
          <LiveChatTranscript
            agent={agent}
            state={state}
            activeRun={activeRun}
            latestRun={latestRun}
            activeRunId={activeRunId ?? null}
          />
        )}
      </div>
      <LiveChatPaneCompose
        agentName={agent.name}
        spaceName={space.name}
        draft={state.draft}
        setDraft={setDraft}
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
      />
    </section>
  )
}