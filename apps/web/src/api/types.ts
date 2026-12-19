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
  runtime_mode?: string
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

export interface ContextSummary {
  agent_name: string
  model: string
  harness: string
  soul_loaded: boolean
  memory_notes: number
  skills: string[]
  projects: string[]
  wiki_notes: number
}

export interface ThreadSnapshot {
  v: number
  space_id: string
  cursor: number
  thread: ThreadInfo
  messages: MessageRecord[]
  runs: RunRecord[]
  tools: ToolRecord[]
  context_summary?: ContextSummary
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

// ---------------------------------------------------------------------------
// Phase 2 & 3 API types: Git spaces, agents, projects, files, history, wiki
// ---------------------------------------------------------------------------

export interface DiagnosticItem {
  file: string
  field?: string
  severity: 'error' | 'warning' | 'repaired' | string
  message: string
  fix?: string
}

export interface AgentDetail {
  id: string
  space_id: string
  name: string
  role: string
  is_main: boolean
  color: string
  shape?: string
  avatar?: string
  model: string
  use_default_model: boolean
  account_alias?: string
  harness?: string
  fallbacks?: { model: string; account_alias?: string; harness: string }[]
  skills: string[]
  projects: string[]
  delegates: string[]
  credential_aliases: string[]
  soul: string
  soul_revision: string
  yaml_revision: string
  profile_id?: string
}

export interface ProjectBindingInfo {
  id: string
  alias: string
  description: string
  remote_url?: string
  bound: boolean
  kind: string
  branch?: string
  dirty_count: number
  missing_hint?: string
}

export interface GitCommitSummary {
  sha: string
  short_sha: string
  summary: string
  author: string
  timestamp: string
}

export interface GitHistoryResponse {
  v: number
  space_id: string
  project_id?: string
  kind: string
  branch: string
  dirty_count: number
  ahead: number
  behind: number
  has_remote: boolean
  paused: boolean
  status_hint?: string
  commits: GitCommitSummary[]
}

export interface WikiIndexSummary {
  backend: string
  status: string
  note_count: number
  last_indexed_at?: string
  last_error?: string
}

export interface SpaceDetailResponse {
  v: number
  id: string
  portable_id: string
  name: string
  main_agent_id: string
  default_model: string
  is_clone: boolean
  agents: AgentDetail[]
  threads: ThreadInfo[]
  projects: ProjectBindingInfo[]
  wiki_index: WikiIndexSummary
  repairs: string[]
  diagnostics: DiagnosticItem[]
  missing_bindings: string[]
  memberships?: AgentMembershipGroup[]
}

export interface AgentMembership {
  space_id: string
  name: string
  assigned: boolean
  main: boolean
  agent_id?: string
}

export interface AgentMembershipGroup {
  agent_id: string
  spaces: AgentMembership[]
}

export interface FileEntry {
  root: string
  path: string
  full_path: string
  is_dir: boolean
  size_bytes: number
  revision?: string
}

export interface FileListResponse {
  v: number
  space_id: string
  root?: string
  entries: FileEntry[]
}

export interface FileReadResponse {
  v: number
  space_id: string
  root: string
  path: string
  revision: string
  text?: string
  size_bytes: number
  is_binary: boolean
}

export interface FileSaveResponse {
  v: number
  space_id: string
  root: string
  path: string
  revision: string
  size_bytes: number
}

export interface RevisionConflictResult {
  conflict: true
  current_revision: string
  current_text?: string
  message: string
}

export type SaveFileOutcome =
  | ({ conflict: false } & FileSaveResponse)
  | RevisionConflictResult

export interface WikiSearchHit {
  path: string
  title: string
  heading?: string
  score: number
  snippet: string
}

export interface WikiSearchResponse {
  v: number
  space_id: string
  query: string
  backend: string
  status: string
  hits: WikiSearchHit[]
}

export interface WikiLinkItem {
  source_path: string
  raw_target: string
  resolved_path?: string
  status: string
  display_text: string
  heading?: string
}

export interface WikiLinksResponse {
  v: number
  space_id: string
  path: string
  outgoing: WikiLinkItem[]
  backlinks: WikiLinkItem[]
  unresolved: WikiLinkItem[]
  related: string[]
}

// ---------------------------------------------------------------------------
// Phase 4 API types: Provider accounts, service credentials, Git auth, usage
// ---------------------------------------------------------------------------

export interface ProviderAccountInfo {
  id: string
  provider: string
  alias: string
  billing_space_id?: string
  monthly_fee_cents: number
  currency: string
  billing_month?: string
  created_at: string
  updated_at: string
}

export interface ServiceCredentialInfo {
  id: string
  space_id: string
  alias: string
  upstream_origin: string
  scheme: string
  header_name: string
  created_at: string
  updated_at: string
}

export interface SpaceGitAuthInfo {
  space_id: string
  connected: boolean
  provider_host?: string
  username?: string
  updated_at?: string
}

export type {
  OverviewAgentActivity,
  SpaceUsageSummaryResponse,
  UsageRecord,
} from './usageTypes'
