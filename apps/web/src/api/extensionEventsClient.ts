import { requestJson } from './client'

/**
 * `changed`: the file is not the one that was approved, or an agent of it was made anew. `unusable`: it cannot
 * run, or it holds a character that does not show.
 */
export type SubscriptionState = 'approved' | 'changed' | 'unusable'

/** A workflow that is on for an event. Only an `approved` one starts. */
export interface EventSubscription {
  event: string
  workflow: string
  /** Whose chat the event goes to. */
  agent_id: string
  state: SubscriptionState
  /** Why it is unusable. */
  error?: string
  /** It cannot start now, and the oldest event that is not done has not started it yet. */
  event_waits: boolean
}

/** Someone whom the owner allowed, or who was refused. */
export interface EventSender {
  /** The id that the service gives, not a name. */
  id: string
  allowed: boolean
  /** The last event that was refused. `preview` is a stranger's text. */
  refused?: { event: string; preview: string; at: string }
}

/** What the owner decided about the events of an extension, and how the last one went. */
export interface EventRules {
  subscriptions: EventSubscription[]
  /** Where the service sends its events. Null when Polvo has no public address. */
  webhook_url: string | null
  open_to_everyone: boolean
  /** The allowed ones by id, then the refused ones, the last one first. */
  senders: EventSender[]
  last_event_at: string | null
  /** Why an event failed, until another one starts a run. */
  last_error: string | null
  /** Why an event still waits. Polvo tries it again by itself. */
  waiting_error: string | null
  paused_until: string | null
}

/** What the owner reads before a workflow is turned on: the file as it is now, and what it can reach. */
export interface WorkflowReview {
  text: string
  /** Of the file. Sent back to approve exactly this text. */
  sha256: string
  network: boolean
  git_host?: string
  extensions: string[]
  /** The agent of the chat first, then every other agent that a step names. */
  agents: { id: string; name: string; projects: string[]; credentials: string[]; skills: string[] }[]
}

const url = (spaceId: string, id: string, ...path: string[]) =>
  ['/api/v1/spaces', ...[spaceId, 'extensions', id, ...path].map(encodeURIComponent)].join('/')

export const getEventRules = (spaceId: string, id: string) =>
  requestJson<EventRules>(url(spaceId, id, 'events'), { method: 'GET' })

export const setOpenToEveryone = (spaceId: string, id: string, open: boolean) =>
  requestJson<EventRules>(url(spaceId, id, 'events'), {
    method: 'PATCH',
    body: JSON.stringify({ open_to_everyone: open }),
  })

export const reviewWorkflow = (spaceId: string, id: string, event: string, workflow: string, agentId: string) =>
  requestJson<WorkflowReview>(
    `${url(spaceId, id, 'events', event, 'workflows', workflow)}?agent_id=${encodeURIComponent(agentId)}`,
    { method: 'GET' },
  )

/** Turns a workflow on, or approves it again. `sha256` is of the review: another text is refused with `workflow_changed`. */
export const approveWorkflow = (
  spaceId: string,
  id: string,
  event: string,
  workflow: string,
  approved: { agent_id: string; sha256: string },
) =>
  requestJson<EventRules>(url(spaceId, id, 'events', event, 'workflows', workflow), {
    method: 'PUT',
    body: JSON.stringify(approved),
  })

export const turnWorkflowOff = (spaceId: string, id: string, event: string, workflow: string) =>
  requestJson<EventRules>(url(spaceId, id, 'events', event, 'workflows', workflow), { method: 'DELETE' })

export async function allowSender(spaceId: string, id: string, sender: string) {
  // A browser reads these in an address as "this folder" and "the one above", also when they are encoded.
  if (sender === '.' || sender === '..') throw new Error(`“${sender}” cannot be allowed: it is not a usable ID.`)
  return requestJson<EventRules>(url(spaceId, id, 'allowlist', sender), { method: 'PUT' })
}

export const removeSender = (spaceId: string, id: string, sender: string) =>
  requestJson<EventRules>(url(spaceId, id, 'allowlist', sender), { method: 'DELETE' })
