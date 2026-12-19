export const API_VERSION = 1

export type RetryPolicy = 'safe' | 'after_change' | 'never'

export interface ApiErrorBody {
  code: string
  message: string
  retry: RetryPolicy
  repair?: string
  run_id?: string
}

export interface ApiErrorEnvelope {
  v: number
  error: ApiErrorBody
}

export type PrereqStatus = 'ok' | 'missing' | 'error'

export interface Prerequisite {
  status: PrereqStatus
  hint: string
}

export interface HealthPrerequisites {
  docker: Prerequisite
  template: Prerequisite
  crabd: Prerequisite
  provider_key: Prerequisite
  data_dir: Prerequisite
}

export interface HealthResponse {
  v: number
  version: string
  prerequisites: HealthPrerequisites
}

export interface PairRequest {
  code: string
}

export interface PairResponse {
  v: number
  authenticated: boolean
  principal: string
}

export interface AgentInfo {
  id: string
  space_id: string
  name: string
}

export interface ThreadInfo {
  id: string
  space_id: string
  agent_id: string
  title: string
  native_session_id?: string
  created_at: string
  updated_at: string
}

export interface SpaceInfo {
  id: string
  name: string
  agents: AgentInfo[]
  threads: ThreadInfo[]
}

export interface SpacesResponse {
  v: number
  spaces: SpaceInfo[]
}

export type MessageRole = 'user' | 'assistant' | string

export interface MessageRecord {
  id: string
  space_id: string
  thread_id: string
  run_id?: string
  role: MessageRole
  text: string
  status: string
  created_at: string
  updated_at: string
}

export type RunOutcome =
  | 'succeeded'
  | 'failed'
  | 'cancelled'
  | 'interrupted'
  | 'sandbox_lost'

export interface RunError {
  code: string
  message: string
}

export interface RunRecord {
  id: string
  space_id: string
  thread_id: string
  agent_id: string
  user_message_id: string
  status: string
  outcome?: RunOutcome
  error?: RunError
  input_tokens?: number
  output_tokens?: number
  created_at: string
  started_at?: string
  finished_at?: string
}

export interface ToolRecord {
  tool_call_id: string
  run_id: string
  name: string
  status: string
  is_error?: boolean
  summary: string
}

export interface ThreadSnapshot {
  v: number
  space_id: string
  cursor: number
  thread: ThreadInfo
  messages: MessageRecord[]
  runs: RunRecord[]
  tools: ToolRecord[]
}

export interface SendCommand {
  v: number
  command: 'send'
  space_id: string
  thread_id: string
  request_id: string
  text: string
}

export interface CancelCommand {
  v: number
  command: 'cancel'
  space_id: string
  run_id: string
  request_id: string
}

export type CommandRequest = SendCommand | CancelCommand

export interface SendAck {
  v: number
  space_id: string
  request_id: string
  message_id: string
  run_id: string
}

export interface CancelAck {
  v: number
  space_id: string
  request_id: string
  run_id: string
  status: 'cancelling' | string
}

export interface MessageCreatedData {
  message_id: string
  role: MessageRole
  text: string
  status: string
}

export interface MessageDeltaData {
  message_id: string
  text: string
}

export interface MessageCompletedData {
  message_id: string
  text: string
}

export interface RunQueuedData {
  run_id: string
  user_message_id: string
}

export interface RunStartedData {
  run_id: string
}

export interface ToolStartedData {
  tool_call_id: string
  name: string
  summary: string
}

export interface ToolFinishedData {
  tool_call_id: string
  is_error: boolean
  summary: string
}

export interface RunUsageData {
  input_tokens: number
  output_tokens: number
}

export interface RunFinishedData {
  outcome: RunOutcome
  error?: RunError
}

export interface StreamResetData {
  reason: string
  current_cursor: number
}

export type EventKind =
  | 'message.created'
  | 'message.delta'
  | 'message.completed'
  | 'run.queued'
  | 'run.started'
  | 'run.usage'
  | 'run.finished'
  | 'tool.started'
  | 'tool.finished'
  | 'stream.reset'
  | string

export interface EventEnvelope<T = unknown> {
  v: number
  space_id: string
  cursor: number
  thread_id: string
  run_id?: string
  kind: EventKind
  data: T
}

export type BackendProbeResult =
  | { state: 'authed'; health: HealthResponse }
  | { state: 'unauthed' }
  | { state: 'absent' }
