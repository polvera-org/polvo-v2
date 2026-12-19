import { useContext, useEffect, useState } from 'react'
import type { ReactNode } from 'react'
import { createThread, type ThreadInfo } from '../../api'
import type { Agent } from '../../shared/model'
import { LiveBackendContext, LiveChatPane } from './LiveChatPane'

function threadForAgent(threads: ThreadInfo[], agentId: string, requested?: string) {
  if (requested && requested !== 'main') {
    const match = threads.find((t) => t.id === requested && t.agent_id === agentId)
    if (match) return match
  }
  return threads.find((t) => t.agent_id === agentId) ?? null
}

export function LiveAgentChat({
  agent,
  threadId,
  header,
}: {
  agent: Agent
  threadId?: string
  header: (tools?: ReactNode) => ReactNode
}) {
  const live = useContext(LiveBackendContext)
  const space = live.space
  const [thread, setThread] = useState<ThreadInfo | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!space) return
    const existing = threadForAgent(space.threads, agent.id, threadId)
    if (existing) {
      setThread(existing)
      setError(null)
      return
    }
    let cancelled = false
    void createThread(space.id, agent.id, 'Main')
      .then(async (created) => {
        if (cancelled) return
        setThread(created)
        await live.refresh()
      })
      .catch((err) => {
        if (!cancelled) setError(err instanceof Error ? err.message : 'Could not open a thread')
      })
    return () => {
      cancelled = true
    }
  }, [agent.id, live.refresh, space, threadId])

  if (!space) {
    return (
      <section className="pv-content" aria-label={`Chat with ${agent.name}`}>
        {header()}
        <div className="pv-content-empty">
          <strong>No space selected</strong>
          <span>Create or open a space to start chatting.</span>
        </div>
      </section>
    )
  }
  if (error) {
    return (
      <section className="pv-content" aria-label={`Chat with ${agent.name}`}>
        {header()}
        <div className="pv-content-empty">
          <strong>Chat unavailable</strong>
          <span>{error}</span>
        </div>
      </section>
    )
  }
  if (!thread) {
    return (
      <section className="pv-content" aria-label={`Chat with ${agent.name}`}>
        {header()}
        <div className="pv-content-empty">
          <strong>Opening conversation…</strong>
        </div>
      </section>
    )
  }
  return <LiveChatPane agent={agent} space={space} thread={thread} header={header} />
}
