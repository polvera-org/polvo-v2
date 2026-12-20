import { useEffect, useRef } from 'react'
import type { FormEvent, KeyboardEvent, ReactNode } from 'react'
import { useThread, type SpaceInfo, type ThreadInfo } from '../../api'
import type { Agent } from '../../shared/model'
import { usePlanRunsContext } from '../plans/PlanRunsProvider'
import { ChatPaneCompose } from './ChatPaneCompose'
import { ChatPaneScroll } from './ChatPaneScroll'
import './chat.css'

export function ChatPane({
  agent,
  space,
  thread,
  header,
  previewPlan,
}: {
  agent: Agent
  space: SpaceInfo
  thread: ThreadInfo
  header: (tools?: ReactNode) => ReactNode
  previewPlan: (path: string) => void
}) {
  const plans = usePlanRunsContext()
  const { state, activeRunId, isSending, isCancelling, setDraft, send, cancel, clearError } =
    useThread(space.id, thread.id)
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

  useEffect(() => {
    void plans.refresh()
  }, [plans.refresh, state.cursor, thread.id])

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
          className="pv-status"
          data-status={state.status}
          title={`${space.name} · cursor ${state.cursor}`}
        >
          <span className="pv-dot" />
          {statusLabel}
        </span>,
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
      />
      <ChatPaneCompose
        agent={agent}
        spaceId={space.id}
        agentName={agent.name}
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
