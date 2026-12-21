import { requestJson } from './client'

export interface OAuthSession {
  id: string
  provider: string
  url?: string
  status: 'pending' | 'succeeded' | 'failed' | string
  needs_code: boolean
  /** While pending: installing Claude Code and Antigravity, getting the page, or waiting at `url`. */
  step: 'installing' | 'starting' | 'waiting'
  error?: string
}

export async function startOAuth(req: {
  provider: string
  alias: string
  billing_space_id?: string
  monthly_fee_cents?: number
}): Promise<{ v: number; session: OAuthSession }> {
  return requestJson('/api/v1/credentials/oauth/start', {
    method: 'POST',
    body: JSON.stringify(req),
  })
}

export async function getOAuthSession(id: string): Promise<{ v: number; session: OAuthSession }> {
  return requestJson(`/api/v1/credentials/oauth/${encodeURIComponent(id)}`, { method: 'GET' })
}

/** Stops a pending sign-in on the server: its login program and container go away. */
export async function cancelOAuth(id: string): Promise<{ v: number; session: OAuthSession }> {
  return requestJson(`/api/v1/credentials/oauth/${encodeURIComponent(id)}`, { method: 'DELETE' })
}

export async function submitOAuthCode(
  id: string,
  code: string,
): Promise<{ v: number; session: OAuthSession }> {
  return requestJson(`/api/v1/credentials/oauth/${encodeURIComponent(id)}/code`, {
    method: 'POST',
    body: JSON.stringify({ code }),
  })
}
