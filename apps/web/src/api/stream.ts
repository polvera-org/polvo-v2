import type { EventEnvelope } from './types'

const RETRY_MS = 1_000

export interface SpaceListener {
  /** The stream is open: everything sent from now on arrives. Load here. */
  open?: () => void
  /** The stream broke off and events may be missing. It opens again after a moment. */
  lost?: () => void
  event?: (event: EventEnvelope) => void
}

const listeners = new Set<{ spaceId: string; on: SpaceListener }>()
let openSpaceId: string | null = null

/** Opens the one event stream of this tab, and opens it again until the returned function stops it. */
export function openSpaceStream(spaceId: string): () => void {
  let source: EventSource
  let retry: ReturnType<typeof setTimeout>

  function tell(call: (on: SpaceListener) => void) {
    for (const listener of [...listeners]) if (listener.spaceId === spaceId) call(listener.on)
  }

  function connect() {
    source = new EventSource(eventsUrl(spaceId), { withCredentials: true })
    source.onopen = () => {
      openSpaceId = spaceId
      tell((on) => on.open?.())
    }
    source.onmessage = (message: MessageEvent<string>) => {
      const event = parseEvent(message.data)
      if (event?.space_id === spaceId) tell((on) => on.event?.(event))
    }
    // The browser retries only some failures, so every failure is handled here.
    source.onerror = () => {
      stop()
      tell((on) => on.lost?.())
      retry = setTimeout(connect, RETRY_MS)
    }
  }

  function stop() {
    clearTimeout(retry)
    source.close()
    openSpaceId = null
  }

  connect()
  return stop
}

/** Follows the stream of a space. `open` is called at once if the stream is open already. */
export function listenToSpace(spaceId: string, on: SpaceListener): () => void {
  const listener = { spaceId, on }
  listeners.add(listener)
  if (openSpaceId === spaceId) on.open?.()
  return () => {
    listeners.delete(listener)
  }
}

export function eventsUrl(spaceId: string): string {
  return `/api/v1/spaces/${encodeURIComponent(spaceId)}/events`
}

function parseEvent(text: string): EventEnvelope | null {
  try {
    const value = JSON.parse(text) as Partial<EventEnvelope> | null
    const valid =
      value?.v === 1 &&
      typeof value.space_id === 'string' &&
      typeof value.cursor === 'number' &&
      typeof value.thread_id === 'string' &&
      typeof value.kind === 'string'
    return valid ? (value as EventEnvelope) : null
  } catch {
    return null
  }
}
