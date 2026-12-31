import type { ActivityResponse } from './activityTypes'
import type { RunTrace } from './traceTypes'
import {
  isApiErrorEnvelope,
  mapApiErrorBody,
  mapApiErrorCode,
  PolvoApiError,
} from './errors'
import {
  API_VERSION,
  type Attachment,
  type AuthStatus,
  type AgentDetail,
  type BackendProbeResult,
  type CancelAck,
  type CancelCommand,
  type Delegation,
  type DelegationsResponse,
  type WorkflowRun,
  type WorkflowRunResponse,
  type WorkflowRunsResponse,
  type FileListResponse,
  type FileReadResponse,
  type FileSaveResponse,
  type FolderListResponse,
  type GitHistoryResponse,
  type HealthResponse,
  type OwnerProfile,
  type OwnerProfileResponse,
  type ProviderAccountInfo,
  type AvailableModel,
  type SaveFileOutcome,
  type QueuedAck,
  type QueuedMessage,
  type SendAck,
  type SendCommand,
  type ServiceCredentialInfo,
  type SpaceDetailResponse,
  type ExtensionConnection,
  type ExtensionInfo,
  type SpaceGitAuthInfo,
  type SpaceUsageSummaryResponse,
  type SpacesResponse,
  type ThreadInfo,
  type ThreadSnapshot,
  type WikiIndexSummary,
} from './types'
import type { WikiLinksResponse, WikiSearchResponse } from './wikiTypes'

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

async function send(path: string, init: RequestInit): Promise<Response> {
  try {
    return await fetch(path, { ...init, credentials: 'same-origin' })
  } catch {
    // The browser only says "Failed to fetch".
    throw new PolvoApiError(mapApiErrorCode('network_error', 'Polvo cannot be reached.'))
  }
}

export async function requestJson<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers)
  if (init?.body !== undefined && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json')
  }

  const response = await send(path, { ...init, headers })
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

/** Longer than the 20 seconds that the server waits for an arm: its own answer says more. */
const REMOVAL_LIMIT_MS = 30_000

/** Removes what is at `path`. The question that asked stays open until this ends, so it always ends. */
export async function requestRemoval<T>(path: string): Promise<T> {
  const limit = AbortSignal.timeout(REMOVAL_LIMIT_MS)
  try {
    const answer = await requestJson<T>(path, { method: 'DELETE', signal: limit })
    // An answer can also stop halfway.
    limit.throwIfAborted()
    return answer
  } catch (err) {
    if (!limit.aborted) throw err
    throw new Error(
      'No answer came in time, so Polvo does not know whether it was removed. Close this and look if it is still there.',
    )
  }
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
      const auth = await requestJson<AuthStatus>('/api/v1/auth', { signal })
      return { state: 'unauthed', passwordSet: auth.password_set }
    }
    return { state: 'absent' }
  } catch {
    return { state: 'absent' }
  }
}

/** The first sign-in: the pairing code that the server printed, and a new password. */
export async function setUpPassword(code: string, password: string): Promise<void> {
  await requestJson<null>('/api/v1/auth/setup', {
    method: 'POST',
    body: JSON.stringify({ code: code.trim(), password }),
  })
}

export async function signIn(password: string): Promise<void> {
  await requestJson<null>('/api/v1/auth/sign-in', { method: 'POST', body: JSON.stringify({ password }) })
}

export async function signOut(): Promise<void> {
  await requestJson<null>('/api/v1/auth/sign-out', { method: 'POST', body: '{}' })
}

/** Ends every other session. */
export async function changePassword(currentPassword: string, newPassword: string): Promise<void> {
  await requestJson<null>('/api/v1/auth/password', {
    method: 'POST',
    body: JSON.stringify({ current_password: currentPassword, new_password: newPassword }),
  })
}

export async function getProfile(): Promise<OwnerProfile> {
  const { name, language } = await requestJson<OwnerProfileResponse>('/api/v1/profile', { method: 'GET' })
  return { name, language }
}

/** Replaces the whole profile. */
export async function saveProfile(profile: OwnerProfile): Promise<void> {
  await requestJson<null>('/api/v1/profile', { method: 'PUT', body: JSON.stringify(profile) })
}

export async function listSpaces(): Promise<SpacesResponse> {
  return requestJson<SpacesResponse>('/api/v1/spaces', { method: 'GET' })
}

/**
 * The last messages of a thread, with what happened in their time. `before` asks for the ones before
 * that message instead, and `from` for that message and all after it.
 */
export async function getThreadSnapshot(
  spaceId: string,
  threadId: string,
  which: { before: string } | { from: string } | Record<string, never> = {},
): Promise<ThreadSnapshot> {
  const query = new URLSearchParams(which).toString()
  return requestJson<ThreadSnapshot>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/threads/${encodeURIComponent(threadId)}${query && `?${query}`}`,
    { method: 'GET' },
  )
}

export async function attachFile(spaceId: string, threadId: string, file: File): Promise<Attachment> {
  const thread = `/api/v1/spaces/${encodeURIComponent(spaceId)}/threads/${encodeURIComponent(threadId)}`
  return upload(`${thread}/attachments`, file)
}

function upload(folder: string, file: File): Promise<Attachment> {
  // macOS writes an accent as a sign of its own, which the server would replace.
  return requestJson<Attachment>(`${folder}?name=${encodeURIComponent(file.name.normalize())}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/octet-stream' },
    body: file,
  })
}

/** Adds a file to the folder of a task. The server may give it another name. */
export async function addTaskFile(spaceId: string, taskId: string, file: File): Promise<Attachment> {
  return upload(`/api/v1/spaces/${encodeURIComponent(spaceId)}/tasks/${encodeURIComponent(taskId)}/files`, file)
}

/** Where the browser reads a picture in the folder of a task. `path` starts at that folder. */
export function taskPictureUrl(spaceId: string, taskId: string, path: string): string {
  const picture = path.split('/').map(encodeURIComponent).join('/')
  return `/api/v1/spaces/${encodeURIComponent(spaceId)}/tasks/${encodeURIComponent(taskId)}/pictures/${picture}`
}

/** Where the browser reads a picture in an agent's folder. `path` starts at `agents/`. */
export function agentPictureUrl(spaceId: string, path: string): string {
  const picture = path.split('/').map(encodeURIComponent).join('/')
  return `/api/v1/spaces/${encodeURIComponent(spaceId)}/agent-pictures/${picture}`
}

/** Where the browser reads an attached picture. The server sends pictures only. */
export function pictureUrl(spaceId: string, threadId: string, name: string): string {
  return `/api/v1/spaces/${encodeURIComponent(spaceId)}/threads/${encodeURIComponent(threadId)}/attachments/${encodeURIComponent(name)}`
}

/** Where the browser reads a picture that a tool returned. */
export function toolImageUrl(spaceId: string, threadId: string, name: string): string {
  return `/api/v1/spaces/${encodeURIComponent(spaceId)}/threads/${encodeURIComponent(threadId)}/tool-images/${encodeURIComponent(name)}`
}

export async function sendMessage(
  spaceId: string,
  threadId: string,
  text: string,
  requestId: string = generateRequestId(),
): Promise<SendAck | QueuedAck> {
  const payload: SendCommand = {
    v: API_VERSION,
    command: 'send',
    space_id: spaceId,
    thread_id: threadId,
    request_id: requestId,
    text,
  }
  return requestJson<SendAck | QueuedAck>(`/api/v1/spaces/${encodeURIComponent(spaceId)}/commands`, {
    method: 'POST',
    body: JSON.stringify(payload),
  })
}

/** Takes a waiting message out of a chat and gives it back. It fails if the message was just sent. */
export async function removeQueued(spaceId: string, threadId: string, id: string): Promise<QueuedMessage> {
  const thread = `/api/v1/spaces/${encodeURIComponent(spaceId)}/threads/${encodeURIComponent(threadId)}`
  return requestJson<QueuedMessage>(`${thread}/queue/${encodeURIComponent(id)}`, { method: 'DELETE' })
}

/** Sends all that waits in a chat now, with `text` as its last message. The agent is stopped first. */
export async function sendQueueNow(spaceId: string, threadId: string, text?: string): Promise<void> {
  const thread = `/api/v1/spaces/${encodeURIComponent(spaceId)}/threads/${encodeURIComponent(threadId)}`
  await requestJson<null>(`${thread}/queue/send`, { method: 'POST', body: JSON.stringify({ text }) })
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

// ---------------------------------------------------------------------------
// Space, agent, file, history and wiki endpoints
// ---------------------------------------------------------------------------

export async function createOrOpenSpace(
  rootPath: string,
  name?: string,
): Promise<SpaceDetailResponse> {
  return requestJson<SpaceDetailResponse>('/api/v1/spaces', {
    method: 'POST',
    body: JSON.stringify({ root_path: rootPath, name }),
  })
}

/** The folders in `path`, or in the home folder without it. */
export async function listFolders(path?: string): Promise<FolderListResponse> {
  const qs = path ? `?path=${encodeURIComponent(path)}` : ''
  return requestJson<FolderListResponse>(`/api/v1/folders${qs}`, { method: 'GET' })
}

export async function getSpaceDetail(spaceId: string): Promise<SpaceDetailResponse> {
  return requestJson<SpaceDetailResponse>(`/api/v1/spaces/${encodeURIComponent(spaceId)}`, {
    method: 'GET',
  })
}

export async function updateSpace(
  spaceId: string,
  patch: { name?: string; main_agent_id?: string; default_model?: string; network?: boolean },
): Promise<SpaceDetailResponse> {
  return requestJson<SpaceDetailResponse>(`/api/v1/spaces/${encodeURIComponent(spaceId)}`, {
    method: 'PATCH',
    body: JSON.stringify(patch),
  })
}

export async function createThread(
  spaceId: string,
  agentId: string,
  title?: string,
): Promise<ThreadInfo> {
  return requestJson<ThreadInfo>(`/api/v1/spaces/${encodeURIComponent(spaceId)}/threads`, {
    method: 'POST',
    body: JSON.stringify({ agent_id: agentId, title }),
  })
}

export async function deleteThread(spaceId: string, threadId: string): Promise<void> {
  await requestJson(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/threads/${encodeURIComponent(threadId)}`,
    { method: 'DELETE' },
  )
}

export async function createAgent(
  spaceId: string,
  req: { name: string; role?: string; color?: string; shape?: string; model?: string; soul?: string },
): Promise<AgentDetail> {
  return requestJson<AgentDetail>(`/api/v1/spaces/${encodeURIComponent(spaceId)}/agents`, {
    method: 'POST',
    body: JSON.stringify(req),
  })
}

export async function updateAgent(
  spaceId: string,
  agentId: string,
  patch: Record<string, unknown>,
): Promise<AgentDetail> {
  return requestJson<AgentDetail>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/agents/${encodeURIComponent(agentId)}`,
    {
      method: 'PATCH',
      body: JSON.stringify(patch),
    },
  )
}

export async function deleteAgentApi(spaceId: string, agentId: string): Promise<void> {
  await requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/agents/${encodeURIComponent(agentId)}`, {
    method: 'DELETE',
  })
}

export async function attachProject(
  spaceId: string,
  localPath: string,
  alias?: string,
  description?: string,
): Promise<SpaceDetailResponse> {
  return requestJson<SpaceDetailResponse>(`/api/v1/spaces/${encodeURIComponent(spaceId)}/projects`, {
    method: 'POST',
    body: JSON.stringify({ local_path: localPath, alias, description }),
  })
}

export async function removeProject(spaceId: string, projectId: string): Promise<void> {
  await requestJson(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/projects/${encodeURIComponent(projectId)}`,
    { method: 'DELETE' },
  )
}

export async function getSpaceHistory(spaceId: string): Promise<GitHistoryResponse> {
  return requestJson<GitHistoryResponse>(`/api/v1/spaces/${encodeURIComponent(spaceId)}/history`, {
    method: 'GET',
  })
}

export async function listSpaceFiles(spaceId: string, root?: string): Promise<FileListResponse> {
  const qs = root ? `?root=${encodeURIComponent(root)}` : ''
  return requestJson<FileListResponse>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/files${qs}`,
    { method: 'GET' },
  )
}

export async function readSpaceFile(
  spaceId: string,
  root: string,
  path: string,
): Promise<FileReadResponse> {
  const qs = `?root=${encodeURIComponent(root)}&path=${encodeURIComponent(path)}`
  return requestJson<FileReadResponse>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/file${qs}`,
    { method: 'GET' },
  )
}

/**
 * Save a file with expected_revision. On 409 revision_conflict returns `{ conflict: true, current_revision, current_text }`
 * so the UI never discards the user's draft.
 */
export async function saveSpaceFile(
  spaceId: string,
  root: string,
  path: string,
  text: string,
  expectedRevision?: string,
): Promise<SaveFileOutcome> {
  const response = await send(`/api/v1/spaces/${encodeURIComponent(spaceId)}/file`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      root,
      path,
      text,
      expected_revision: expectedRevision,
    }),
  })
  const data = await readJsonSafe(response)
  if (response.status === 409 && data && typeof data === 'object' && 'current_revision' in data) {
    const d = data as {
      current_revision: string
      current_text?: string
    }
    return {
      conflict: true,
      current_revision: d.current_revision,
      current_text: d.current_text,
    }
  }
  if (!response.ok) {
    if (isApiErrorEnvelope(data)) {
      throw new PolvoApiError(mapApiErrorBody(data.error, response.status))
    }
    throw new PolvoApiError(mapApiErrorCode('internal_error', `HTTP ${response.status}`, response.status))
  }
  return { conflict: false, ...(data as FileSaveResponse) }
}

export async function createSpaceFile(
  spaceId: string,
  root: string,
  path: string,
  text: string,
): Promise<FileSaveResponse> {
  return requestJson<FileSaveResponse>(`/api/v1/spaces/${encodeURIComponent(spaceId)}/file`, {
    method: 'POST',
    body: JSON.stringify({ root, path, text }),
  })
}

export async function deleteSpaceFile(spaceId: string, root: string, path: string): Promise<void> {
  const qs = `?root=${encodeURIComponent(root)}&path=${encodeURIComponent(path)}`
  await requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/file${qs}`, { method: 'DELETE' })
}

export async function searchWiki(
  spaceId: string,
  query: string,
  limit = 12,
): Promise<WikiSearchResponse> {
  const qs = `?q=${encodeURIComponent(query)}&limit=${limit}`
  return requestJson<WikiSearchResponse>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/wiki/search${qs}`,
    { method: 'GET' },
  )
}

export async function getWikiLinks(spaceId: string, path: string): Promise<WikiLinksResponse> {
  const qs = `?path=${encodeURIComponent(path)}`
  return requestJson<WikiLinksResponse>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/wiki/links${qs}`,
    { method: 'GET' },
  )
}

// ---------------------------------------------------------------------------
// Credentials, space Git auth and space usage endpoints
// ---------------------------------------------------------------------------

export async function listProviderAccounts(): Promise<{ v: number; accounts: ProviderAccountInfo[] }> {
  return requestJson('/api/v1/credentials/providers', { method: 'GET' })
}

export async function upsertProviderAccount(req: {
  provider: string
  alias: string
  secret: string
  billing_space_id?: string
  monthly_fee_cents?: number
  currency?: string
  billing_month?: string
}): Promise<ProviderAccountInfo> {
  return requestJson('/api/v1/credentials/providers', {
    method: 'POST',
    body: JSON.stringify(req),
  })
}

/** Sends one small request with the account. Fails with `provider_check_failed` and the provider's error. */
export async function checkProviderAccount(id: string, model?: string): Promise<void> {
  await requestJson<null>(`/api/v1/credentials/providers/${encodeURIComponent(id)}/check`, {
    method: 'POST',
    body: JSON.stringify({ model }),
  })
}

/** Changes the monthly fee or the models of an account, without signing in again. */
export async function updateProviderAccount(
  id: string,
  change: { monthly_fee_cents?: number; models?: string[] },
): Promise<void> {
  await requestJson(`/api/v1/credentials/providers/${encodeURIComponent(id)}`, {
    method: 'PATCH',
    body: JSON.stringify(change),
  })
}

/** The models the provider offers the account, read live with its key. */
export async function listAvailableModels(id: string): Promise<{ v: number; models: AvailableModel[] }> {
  return requestJson(`/api/v1/credentials/providers/${encodeURIComponent(id)}/available-models`, { method: 'GET' })
}

export async function deleteProviderAccount(id: string): Promise<void> {
  await requestJson(`/api/v1/credentials/providers/${encodeURIComponent(id)}`, { method: 'DELETE' })
}

export async function listServiceCredentials(
  spaceId: string,
): Promise<{ v: number; credentials: ServiceCredentialInfo[] }> {
  return requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/credentials/services`, {
    method: 'GET',
  })
}

export async function upsertServiceCredential(
  spaceId: string,
  req: {
    alias: string
    upstream_origin: string
    scheme: 'bearer' | 'api_key_header' | 'basic'
    header_name?: string
    secret: string
  },
): Promise<ServiceCredentialInfo> {
  return requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/credentials/services`, {
    method: 'POST',
    body: JSON.stringify(req),
  })
}

export async function deleteServiceCredential(spaceId: string, id: string): Promise<void> {
  await requestJson(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/credentials/services/${encodeURIComponent(id)}`,
    { method: 'DELETE' },
  )
}

export async function listExtensions(spaceId: string): Promise<{ v: number; extensions: ExtensionInfo[] }> {
  return requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/extensions`, { method: 'GET' })
}

/** Connects the extension, or changes its connection. */
export async function connectExtension(
  spaceId: string,
  id: string,
  connection: ExtensionConnection,
): Promise<ExtensionInfo> {
  return requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/extensions/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(connection),
  })
}

/** Saves a step of the setup. A credential can still be missing, and nothing at all gives it a webhook address. */
export async function setUpExtension(
  spaceId: string,
  id: string,
  step: ExtensionConnection,
): Promise<ExtensionInfo> {
  return requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/extensions/${encodeURIComponent(id)}/setup`, {
    method: 'PUT',
    body: JSON.stringify(step),
  })
}

export async function disconnectExtension(spaceId: string, id: string): Promise<void> {
  await requestRemoval(`/api/v1/spaces/${encodeURIComponent(spaceId)}/extensions/${encodeURIComponent(id)}`)
}

export async function getSpaceGitAuth(spaceId: string): Promise<SpaceGitAuthInfo> {
  return requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/git-auth`, { method: 'GET' })
}

export async function upsertSpaceGitAuth(
  spaceId: string,
  req: { provider_host: string; username?: string; token: string },
): Promise<SpaceGitAuthInfo> {
  return requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/git-auth`, {
    method: 'PUT',
    body: JSON.stringify(req),
  })
}

export async function deleteSpaceGitAuth(spaceId: string): Promise<void> {
  await requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/git-auth`, { method: 'DELETE' })
}

/** Everything a chat gave to teammates, oldest first. */
export async function listDelegations(spaceId: string, parentThreadId: string): Promise<Delegation[]> {
  const query = new URLSearchParams({ parent_thread_id: parentThreadId })
  const path = `/api/v1/spaces/${encodeURIComponent(spaceId)}/delegations?${query}`
  return (await requestJson<DelegationsResponse>(path, { method: 'GET' })).delegations
}

/** Every workflow run that a chat started, oldest first. */
export async function listWorkflowRuns(spaceId: string, originThreadId: string): Promise<WorkflowRun[]> {
  const query = new URLSearchParams({ origin_thread_id: originThreadId })
  const path = `/api/v1/spaces/${encodeURIComponent(spaceId)}/workflows/runs?${query}`
  return (await requestJson<WorkflowRunsResponse>(path, { method: 'GET' })).runs
}

const workflowRunPath = (spaceId: string, runId: string) =>
  `/api/v1/spaces/${encodeURIComponent(spaceId)}/workflows/runs/${encodeURIComponent(runId)}`

/** Stops a run. The answer says `stopping` if its steps had not all stopped in time. */
export async function stopWorkflowRun(spaceId: string, runId: string): Promise<WorkflowRun> {
  const path = `${workflowRunPath(spaceId, runId)}/cancel`
  return (await requestJson<WorkflowRunResponse>(path, { method: 'POST' })).run
}

/** Tries a failed or stopped step again. */
export async function retryWorkflowStep(spaceId: string, runId: string, stepId: string): Promise<WorkflowRun> {
  const path = `${workflowRunPath(spaceId, runId)}/steps/${encodeURIComponent(stepId)}/retry`
  return (await requestJson<WorkflowRunResponse>(path, { method: 'POST' })).run
}

export async function getActivity(spaceId: string, since: Date): Promise<ActivityResponse> {
  const query = new URLSearchParams({ since: since.toISOString() })
  return requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/activity?${query}`, { method: 'GET' })
}

/** What is stored about one turn. */
export async function getRunTrace(spaceId: string, runId: string): Promise<RunTrace> {
  return requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/runs/${encodeURIComponent(runId)}/trace`, {
    method: 'GET',
  })
}

/** The owner has seen how a turn ended: it no longer waits for him. */
export async function dismissRun(spaceId: string, runId: string): Promise<void> {
  await requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/runs/${encodeURIComponent(runId)}/dismiss`, {
    method: 'POST',
  })
}

export async function getSpaceUsage(spaceId: string): Promise<SpaceUsageSummaryResponse> {
  return requestJson(`/api/v1/spaces/${encodeURIComponent(spaceId)}/usage`, { method: 'GET' })
}
