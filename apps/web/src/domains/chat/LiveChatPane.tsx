import { createContext, useCallback, useContext, useEffect, useRef, useState } from 'react'
import type { FormEvent, KeyboardEvent, ReactNode } from 'react'
import {
  ArrowUpIcon,
  CircleNotchIcon,
  StopIcon,
  WrenchIcon,
  XIcon,
} from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import {
  listSpaces,
  mapUnknownError,
  pair,
  probeBackend,
  useLiveThread,
  type HealthResponse,
  type MappedApiError,
  type SpaceInfo,
  type ThreadInfo,
} from '../../api'
import './live.css'

export type BackendStatus = 'checking' | 'absent' | 'unauthed' | 'authed'

export interface LiveBackendContextValue {
  status: BackendStatus
  health: HealthResponse | null
  spaces: SpaceInfo[]
  space: SpaceInfo | null
  thread: ThreadInfo | null
  error: MappedApiError | null
  isPairing: boolean
  submitPairCode: (code: string) => Promise<boolean>
  refresh: () => Promise<void>
}

const defaultBackendContext: LiveBackendContextValue = {
  status: 'absent',
  health: null,
  spaces: [],
  space: null,
  thread: null,
  error: null,
  isPairing: false,
  submitPairCode: async () => false,
  refresh: async () => {},
}

export const LiveBackendContext = createContext<LiveBackendContextValue>(defaultBackendContext)

function selectPrimaryTarget(spaces: SpaceInfo[]): {
  space: SpaceInfo | null
  thread: ThreadInfo | null
} {
  for (const space of spaces) {
    const firstThread = space.threads[0]
    if (firstThread) {
      return { space, thread: firstThread }
    }
  }
  return { space: spaces[0] ?? null, thread: null }
}

export function LiveBackendProvider({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<BackendStatus>('checking')
  const [health, setHealth] = useState<HealthResponse | null>(null)
  const [spaces, setSpaces] = useState<SpaceInfo[]>([])
  const [space, setSpace] = useState<SpaceInfo | null>(null)
  const [thread, setThread] = useState<ThreadInfo | null>(null)
  const [error, setError] = useState<MappedApiError | null>(null)
  const [isPairing, setIsPairing] = useState(false)

  const refresh = useCallback(async () => {
    const probe = await probeBackend()
    if (probe.state === 'absent') {
      setStatus('absent')
      setHealth(null)
      setSpaces([])
      setSpace(null)
      setThread(null)
      setError(null)
      return
    }
    if (probe.state === 'unauthed') {
      setStatus('unauthed')
      setHealth(null)
      setSpaces([])
      setSpace(null)
      setThread(null)
      setError(null)
      return
    }
    setHealth(probe.health)
    try {
      const res = await listSpaces()
      setSpaces(res.spaces)
      const target = selectPrimaryTarget(res.spaces)
      setSpace(target.space)
      setThread(target.thread)
      setError(null)
      setStatus('authed')
    } catch (err) {
      const mapped = mapUnknownError(err)
      setError(mapped)
      setStatus(mapped.code === 'unauthorized' ? 'unauthed' : 'authed')
    }
  }, [])

  useEffect(() => {
    void refresh()
  }, [refresh])

  const submitPairCode = useCallback(
    async (code: string): Promise<boolean> => {
      const trimmed = code.trim()
      if (!trimmed || isPairing) return false
      setIsPairing(true)
      setError(null)
      try {
        await pair(trimmed)
        await refresh()
        return true
      } catch (err) {
        setError(mapUnknownError(err))
        return false
      } finally {
        setIsPairing(false)
      }
    },
    [isPairing, refresh],
  )

  return (
    <LiveBackendContext.Provider
      value={{
        status,
        health,
        spaces,
        space,
        thread,
        error,
        isPairing,
        submitPairCode,
        refresh,
      }}
    >
      {children}
    </LiveBackendContext.Provider>
  )
}

export function PairingChatPane({
  agent,
  header,
}: {
  agent: Agent
  header: (tools?: ReactNode) => ReactNode
}) {
  const { submitPairCode, isPairing, error } = useContext(LiveBackendContext)
  const [code, setCode] = useState('')

  async function onSubmit(event: FormEvent) {
    event.preventDefault()
    const ok = await submitPairCode(code)
    if (ok) setCode('')
  }

  return (
    <section className="pv-content" aria-label={`Chat with ${agent.name}`}>
      {header(
        <span className="pv-live-status" data-status="idle">
          <span className="pv-live-dot" />
          Pairing required
        </span>,
      )}
      <div className="pv-content-scroll" style={{ display: 'flex' }}>
        <div className="pv-live-pair-card">
          <div className="pv-live-pair-header">
            <Avatar agent={agent} size={36} />
            <div>
              <strong>Connect to Polvo server</strong>
              <span>Enter the one-time pairing code printed by the server.</span>
            </div>
          </div>
          {error && (
            <div className="pv-live-error" role="alert">
              <div>
                <strong>{error.title}:</strong> {error.message}
              </div>
            </div>
          )}
          <form className="pv-live-pair-form" onSubmit={onSubmit}>
            <input
              type="text"
              className="pv-live-pair-input"
              value={code}
              onChange={(event) => setCode(event.target.value)}
              placeholder="Pairing code"
              aria-label="Pairing code"
              autoComplete="off"
              spellCheck={false}
            />
            <button
              type="submit"
              className="pv-live-pair-submit"
              disabled={!code.trim() || isPairing}
            >
              {isPairing ? 'Pairing…' : 'Pair'}
            </button>
          </form>
          <div className="pv-live-hint">
            Uses an HttpOnly session cookie on this origin. No tokens are placed in URLs.
          </div>
        </div>
      </div>
    </section>
  )
}

export function LiveChatPane({
  agent,
  space,
  thread,
  header,
}: {
  agent: Agent
  space: SpaceInfo
  thread: ThreadInfo
  header: (tools?: ReactNode) => ReactNode
}) {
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
    if (sig !== previousCount.current && scroll.current) {
      scroll.current.scrollTop = scroll.current.scrollHeight
    }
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
            <Avatar agent={agent} size={48} />
            <strong>Connected to {space.name}</strong>
            <span>Send a message to start a live run on {thread.title}.</span>
          </div>
        ) : (
          <div className="pv-content-transcript" role="log" aria-label="Conversation">
            <div className="pv-content-date">Today</div>
            {state.messages.map((message) => {
              const run = message.run_id
                ? state.runs.find((r) => r.id === message.run_id)
                : undefined
              const tools =
                message.role === 'assistant' && message.run_id
                  ? state.tools.filter((t) => t.run_id === message.run_id)
                  : []
              const showOutcome =
                message.role === 'assistant' &&
                run?.outcome &&
                run.outcome !== 'succeeded'

              return message.role === 'user' ? (
                <div className="pv-content-user" key={message.id}>
                  <div className="pv-content-user-label">You</div>
                  <div className="pv-content-bubble">
                    <p>{message.text}</p>
                  </div>
                </div>
              ) : (
                <div className="pv-content-agent-message" key={message.id}>
                  <Avatar agent={agent} size={28} />
                  <div className="pv-content-agent-copy">
                    <div className="pv-content-byline">{agent.name}</div>
                    {tools.length > 0 && (
                      <div className="pv-live-tools">
                        {tools.map((tool) => (
                          <span className="pv-live-tool" key={tool.tool_call_id}>
                            <WrenchIcon size={12} />
                            <strong>{tool.name}</strong>
                            <span>· {tool.summary}</span>
                          </span>
                        ))}
                      </div>
                    )}
                    <p>{message.text}</p>
                    {showOutcome && (
                      <span className="pv-live-run-outcome" data-outcome={run.outcome}>
                        {run.outcome}
                      </span>
                    )}
                  </div>
                </div>
              )
            })}
            {activeRun && !state.messages.some((m) => m.run_id === activeRun.id && m.role === 'assistant') && (
              <div className="pv-content-thinking">
                <Avatar agent={agent} size={22} />
                <CircleNotchIcon size={14} />{' '}
                {activeRun.status === 'cancelling'
                  ? `Stopping ${agent.name}…`
                  : `${agent.name} is thinking…`}
              </div>
            )}
            {latestRun &&
              latestRun.outcome &&
              latestRun.outcome !== 'succeeded' &&
              !state.messages.some((m) => m.run_id === latestRun.id && m.role === 'assistant') && (
                <div className="pv-content-agent-message">
                  <Avatar agent={agent} size={28} />
                  <div className="pv-content-agent-copy">
                    <div className="pv-content-byline">{agent.name}</div>
                    <span className="pv-live-run-outcome" data-outcome={latestRun.outcome}>
                      {latestRun.outcome}
                    </span>
                  </div>
                </div>
              )}
          </div>
        )}
      </div>
      <div className="pv-content-compose-area">
        {state.error && (
          <div className="pv-live-error" role="alert">
            <div>
              <strong>{state.error.title}:</strong> {state.error.message}
              {state.error.repair && (
                <div className="pv-live-error-repair">{state.error.repair}</div>
              )}
            </div>
            <button type="button" aria-label="Dismiss error" onClick={clearError}>
              <XIcon size={14} />
            </button>
          </div>
        )}
        <form className="pv-content-compose" onSubmit={(e) => void onSubmit(e)}>
          <textarea
            ref={input}
            rows={2}
            value={state.draft}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={onKeyDown}
            placeholder={`Message ${agent.name}…`}
            aria-label={`Message ${agent.name}`}
          />
          <div className="pv-content-compose-tools">
            <span className="pv-live-hint">{space.name}</span>
            {activeRunId ? (
              <button
                type="button"
                className="pv-live-stop"
                aria-label="Stop run"
                disabled={isCancelling || activeRun?.status === 'cancelling'}
                onClick={() => void cancel(activeRunId)}
              >
                <StopIcon size={14} weight="fill" />
                {isCancelling || activeRun?.status === 'cancelling' ? 'Stopping…' : 'Stop'}
              </button>
            ) : (
              <button
                type="submit"
                className="pv-content-send"
                disabled={isBusy || !state.draft.trim()}
                title="Send message"
                aria-label="Send message"
              >
                <ArrowUpIcon size={17} weight="bold" />
              </button>
            )}
          </div>
        </form>
        <div className="pv-content-compose-caption">
          Enter to send <span>·</span> Shift + Enter for a new line
        </div>
      </div>
    </section>
  )
}
