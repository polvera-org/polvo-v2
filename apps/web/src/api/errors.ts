import type { ApiErrorBody, ApiErrorEnvelope, RetryPolicy } from './types'

export interface MappedApiError {
  code: string
  title: string
  message: string
  retry: RetryPolicy
  repair?: string
  runId?: string
  threadId?: string
  status?: number
}

const ERROR_TITLES: Record<string, string> = {
  unauthorized: 'Authentication required',
  wrong_password: 'Wrong password',
  wrong_pairing_code: 'Wrong pairing code',
  weak_password: 'Password too short',
  too_many_attempts: 'Too many tries',
  forbidden_origin: 'Request origin blocked',
  provider_key_missing: 'Provider API key missing',
  provider_check_failed: 'The model did not answer',
  sandbox_unavailable: 'Sandbox unavailable',
  run_active: 'Run already active',
  request_conflict: 'Duplicate request conflict',
  thread_not_found: 'Thread not found',
  run_not_found: 'Run not found',
  queued_message_not_found: 'Already sent',
  queued_message_offered: 'On its way to the agent',
  space_not_found: 'Space not found',
  proposal_not_found: 'Proposal not found',
  proposal_not_pending: 'Proposal already resolved',
  stale_base: 'Proposal is out of date',
  invalid_schema: 'Proposal is invalid',
  unsupported_version: 'Unsupported API version',
  internal_error: 'Server error',
  network_error: 'Connection lost',
}

const DEFAULT_REPAIR: Record<string, string> = {
  unauthorized: 'Sign in with the owner password.',
  provider_key_missing: 'Set a supported provider API key environment variable and retry.',
  sandbox_unavailable: 'Start Docker or check the configured sandbox backend.',
}

export function isApiErrorEnvelope(value: unknown): value is ApiErrorEnvelope {
  if (!value || typeof value !== 'object') return false
  const record = value as Record<string, unknown>
  if (record.v !== 1) return false
  if (!record.error || typeof record.error !== 'object') return false
  const err = record.error as Record<string, unknown>
  return typeof err.code === 'string' && typeof err.message === 'string'
}

export function mapApiErrorBody(body: ApiErrorBody, status?: number): MappedApiError {
  const retry: RetryPolicy =
    body.retry === 'safe' || body.retry === 'after_change' || body.retry === 'never'
      ? body.retry
      : 'never'
  return {
    code: body.code,
    title: ERROR_TITLES[body.code] ?? 'Request failed',
    message: body.message,
    retry,
    repair: body.repair ?? DEFAULT_REPAIR[body.code],
    runId: body.run_id,
    threadId: body.thread_id,
    status,
  }
}

export function mapApiErrorCode(
  code: string,
  message?: string,
  status?: number,
): MappedApiError {
  return {
    code,
    title: ERROR_TITLES[code] ?? 'Request failed',
    message: message ?? ERROR_TITLES[code] ?? 'An unexpected error occurred.',
    retry: code === 'network_error' || code === 'internal_error' ? 'safe' : 'after_change',
    repair: DEFAULT_REPAIR[code],
    status,
  }
}

export function mapUnknownError(err: unknown): MappedApiError {
  if (err instanceof PolvoApiError) return err.mapped
  if (err instanceof Error) {
    return {
      code: 'network_error',
      title: ERROR_TITLES.network_error,
      message: err.message || 'Could not reach the Polvo server.',
      retry: 'safe',
    }
  }
  return {
    code: 'network_error',
    title: ERROR_TITLES.network_error,
    message: 'Could not reach the Polvo server.',
    retry: 'safe',
  }
}

export class PolvoApiError extends Error {
  readonly mapped: MappedApiError

  constructor(mapped: MappedApiError) {
    super(mapped.message)
    this.name = 'PolvoApiError'
    this.mapped = mapped
  }
}
