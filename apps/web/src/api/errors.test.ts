import { describe, expect, it } from 'vitest'
import {
  isApiErrorEnvelope,
  mapApiErrorBody,
  mapApiErrorCode,
  mapUnknownError,
  PolvoApiError,
} from './errors'

describe('API error mapping', () => {
  it('detects valid v1 error envelopes', () => {
    expect(
      isApiErrorEnvelope({
        v: 1,
        error: { code: 'unauthorized', message: 'Authentication required', retry: 'after_change' },
      }),
    ).toBe(true)
    expect(isApiErrorEnvelope({ v: 2, error: { code: 'x', message: 'y' } })).toBe(false)
    expect(isApiErrorEnvelope(null)).toBe(false)
  })

  it('maps contract error bodies preserving retry, repair, and run_id', () => {
    const runActive = mapApiErrorBody(
      {
        code: 'run_active',
        message: 'A run is already active on this thread',
        retry: 'after_change',
        run_id: 'run_01',
      },
      409,
    )
    expect(runActive).toEqual({
      code: 'run_active',
      title: 'Run already active',
      message: 'A run is already active on this thread',
      retry: 'after_change',
      repair: undefined,
      runId: 'run_01',
      status: 409,
    })

    const missingKey = mapApiErrorBody({
      code: 'provider_key_missing',
      message: 'No provider API key is configured',
      retry: 'after_change',
      repair: 'Set a supported provider API key environment variable and retry.',
    })
    expect(missingKey.title).toBe('Provider API key missing')
    expect(missingKey.repair).toContain('provider API key')

    const sandbox = mapApiErrorBody({
      code: 'sandbox_unavailable',
      message: 'Sandbox backend is unavailable',
      retry: 'after_change',
    })
    expect(sandbox.title).toBe('Sandbox unavailable')
    expect(sandbox.repair).toContain('Docker')
  })

  it('maps error codes with sensible defaults', () => {
    const unauthorized = mapApiErrorCode('unauthorized')
    expect(unauthorized.title).toBe('Authentication required')
    expect(unauthorized.repair).toContain('pairing code')

    const forbidden = mapApiErrorCode('forbidden_origin')
    expect(forbidden.title).toBe('Request origin blocked')

    const conflict = mapApiErrorCode('request_conflict')
    expect(conflict.title).toBe('Duplicate request conflict')

    const unknown = mapApiErrorCode('something_new', 'Unexpected failure', 500)
    expect(unknown.title).toBe('Request failed')
    expect(unknown.message).toBe('Unexpected failure')
    expect(unknown.status).toBe(500)
  })

  it('maps thrown PolvoApiError and generic Error instances', () => {
    const mapped = mapApiErrorCode('thread_not_found', 'Missing thread', 404)
    expect(mapUnknownError(new PolvoApiError(mapped))).toEqual(mapped)

    const net = mapUnknownError(new Error('Failed to fetch'))
    expect(net.code).toBe('network_error')
    expect(net.retry).toBe('safe')
    expect(net.message).toBe('Failed to fetch')
  })
})
