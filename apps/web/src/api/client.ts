import {
  isApiErrorEnvelope,
  mapApiErrorBody,
  mapApiErrorCode,
  PolvoApiError,
} from './errors'
import {
  API_VERSION,
  type BackendProbeResult,
  type CancelAck,
  type CancelCommand,
  type HealthResponse,
  type PairResponse,
  type SendAck,
  type SendCommand,
  type SpacesResponse,
  type ThreadSnapshot,
} from './types'

export function generateRequestId(): string {
  if (typeof globalThis.crypto !== 'undefined' && typeof globalThis.crypto.randomUUID === 'function') {
    return globalThis.crypto.randomUUID()
  }
  // Fallback for older environments without crypto.randomUUID.
  return `req_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`
}

async function readJsonSafe(response: Response): Promise<unknown> {
  const contentType = response.headers.get('content-type') ?? ''
  if (!contentType.includes('application/json')) return null
  try {
    return await response.json()
  } catch {
    return null
  }
}

async function requestJson<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers)
  if (init?.body !== undefined && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json')
  }

  let response: Response
  try {
    response = await fetch(path, {
      ...init,
      headers,
      credentials: 'same-origin',
    })
  } catch (err) {
    throw new PolvoApiError(
      mapApiErrorCode(
        'network_error',
        err instanceof Error ? err.message : 'Network request failed',
      ),
    )
  }

  const data = await readJsonSafe(response)
  if (!response.ok) {
    if (isApiErrorEnvelope(data)) {
      throw new PolvoApiError(mapApiErrorBody(data.error, response.status))
    }
    throw new PolvoApiError(
      mapApiErrorCode(
        response.status === 401 ? 'unauthorized' : 'internal_error',
        `HTTP ${response.status}`,
        response.status,
      ),
    )
  }

  return data as T
}

export async function probeBackend(signal?: AbortSignal): Promise<BackendProbeResult> {
  try {
    const response = await fetch('/api/v1/health', {
      method: 'GET',
      credentials: 'same-origin',
      headers: { Accept: 'application/json' },
      signal,
    })
    const data = await readJsonSafe(response)
    if (response.status === 200 && data && typeof data === 'object' && (data as { v?: unknown }).v === 1) {
      return { state: 'authed', health: data as HealthResponse }
    }
    if (response.status === 401 && isApiErrorEnvelope(data)) {
      return { state: 'unauthed' }
    }
    return { state: 'absent' }
  } catch {
    return { state: 'absent' }
  }
}

export async function pair(code: string): Promise<PairResponse> {
  return requestJson<PairResponse>('/api/v1/auth/pair', {
    method: 'POST',
    body: JSON.stringify({ code: code.trim() }),
  })
}

export async function listSpaces(): Promise<SpacesResponse> {
  return requestJson<SpacesResponse>('/api/v1/spaces', { method: 'GET' })
}

export async function getThreadSnapshot(
  spaceId: string,
  threadId: string,
): Promise<ThreadSnapshot> {
  return requestJson<ThreadSnapshot>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/threads/${encodeURIComponent(threadId)}`,
    { method: 'GET' },
  )
}

export async function sendMessage(
  spaceId: string,
  threadId: string,
  text: string,
  requestId: string = generateRequestId(),
): Promise<SendAck> {
  const payload: SendCommand = {
    v: API_VERSION,
    command: 'send',
    space_id: spaceId,
    thread_id: threadId,
    request_id: requestId,
    text,
  }
  return requestJson<SendAck>(`/api/v1/spaces/${encodeURIComponent(spaceId)}/commands`, {
    method: 'POST',
    body: JSON.stringify(payload),
  })
}

export async function cancelRun(
  spaceId: string,
  runId: string,
  requestId: string = generateRequestId(),
): Promise<CancelAck> {
  const payload: CancelCommand = {
    v: API_VERSION,
    command: 'cancel',
    space_id: spaceId,
    run_id: runId,
    request_id: requestId,
  }
  return requestJson<CancelAck>(`/api/v1/spaces/${encodeURIComponent(spaceId)}/commands`, {
    method: 'POST',
    body: JSON.stringify(payload),
  })
}

/**
 * Builds the SSE stream URL without ever placing credentials or tokens in the query string.
 */
export function buildEventsUrl(spaceId: string, afterCursor: number): string {
  const safeCursor = Number.isFinite(afterCursor) && afterCursor >= 0 ? Math.floor(afterCursor) : 0
  return `/api/v1/spaces/${encodeURIComponent(spaceId)}/events?after=${safeCursor}`
}
