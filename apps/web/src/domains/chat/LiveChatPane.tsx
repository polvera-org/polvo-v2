import { useContext, useState } from 'react'
import type { FormEvent, ReactNode } from 'react'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import './live.css'
import type { LiveChatPaneProps } from './LiveChatPane.types'
import { LiveChatPaneBody } from './LiveChatPaneBody'
import { LiveBackendContext } from './LiveBackendProvider'

export type { BackendStatus, LiveBackendContextValue } from './LiveBackendProvider'
export { LiveBackendContext, LiveBackendProvider } from './LiveBackendProvider'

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
