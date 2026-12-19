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
import type { LiveChatPaneProps } from './LiveChatPane.types'
import { LiveChatPaneBody } from './LiveChatPaneBody'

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

export function LiveChatPane(props: LiveChatPaneProps) {
  return <LiveChatPaneBody {...props} />
}
