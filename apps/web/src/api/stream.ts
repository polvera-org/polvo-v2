import { buildEventsUrl } from './client'
import type { EventEnvelope } from './types'

export interface EventStreamLike {
  onopen: ((ev: Event) => void) | null
  onmessage: ((ev: MessageEvent<string>) => void) | null
  onerror: ((ev: Event) => void) | null
  close(): void
}

export type EventSourceFactory = (url: string, init: EventSourceInit) => EventStreamLike

export interface SubscribeEventsOptions {
  spaceId: string
  afterCursor: number
  onEvent: (event: EventEnvelope) => void
  onOpen?: () => void
  onError?: () => void
  createEventSource?: EventSourceFactory
}

export function isEventEnvelope(value: unknown): value is EventEnvelope {
  if (!value || typeof value !== 'object') return false
  const record = value as Record<string, unknown>
  return (
    record.v === 1 &&
    typeof record.space_id === 'string' &&
    typeof record.cursor === 'number' &&
    typeof record.thread_id === 'string' &&
    typeof record.kind === 'string'
  )
}

export function subscribeSpaceEvents(options: SubscribeEventsOptions): () => void {
  const {
    spaceId,
    afterCursor,
    onEvent,
    onOpen,
    onError,
    createEventSource = (url, init) => new EventSource(url, init),
  } = options

  const url = buildEventsUrl(spaceId, afterCursor)
  const source = createEventSource(url, { withCredentials: true })

  source.onopen = () => {
    onOpen?.()
  }

  source.onmessage = (message) => {
    if (!message.data) return
    try {
      const parsed: unknown = JSON.parse(message.data)
      if (!isEventEnvelope(parsed)) return
      if (parsed.space_id !== spaceId) return
      onEvent(parsed)
    } catch {
      // Ignore malformed SSE frames.
    }
  }

  source.onerror = () => {
    onError?.()
  }

  return () => {
    source.onopen = null
    source.onmessage = null
    source.onerror = null
    source.close()
  }
}
