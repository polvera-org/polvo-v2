import type { FileSyncRecord } from './fileSyncTypes'

export const API_VERSION = 1

export type RetryPolicy = 'safe' | 'after_change' | 'never'

export interface ApiErrorBody {
  code: string
  message: string
  retry: RetryPolicy
  repair?: string
  run_id?: string
  /** The chat to go to, such as the one where a workflow is stopped. */
  thread_id?: string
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

/** `GET /api/v1/auth`, which needs no login. */
export interface AuthStatus {
  v: number
  password_set: boolean
}

export type Language = 'en-US' | 'pt-BR'

export interface OwnerProfile {
  name: string
  /** `null` is the language of the browser. */
  language: Language | null
}

/** `GET /api/v1/profile`. */
export interface OwnerProfileResponse extends OwnerProfile {
  v: number
}

export type ArmState = 'offline' | 'online' | 'needs_update'

/** `missing` is the arm's sentence for why it cannot run them. */
export type ArmWorkbenches = 'ready' | { missing: string }

/** Another computer of the owner that joined this hub. */
export interface Arm {
  id: string
  name: string
  state: ArmState
  joined_at: string
  /** The last time the hub heard from it. Absent when it never connected. */
  last_seen_at?: string
  /** There when the state is `needs_update`. */
  update?: {
    /** Absent when the arm is too old to name one. */
    arm_version?: string
    hub_version: string
  }
  /** As the arm said when it connected. Only an online arm has it, and not one that said nothing. */
  workbenches?: ArmWorkbenches
}

/** `GET /api/v1/arms`. */
export interface ArmsResponse {
  v: number
  arms: Arm[]
  /** The hub's `--public-url`, when it has one. */
  public_url?: string
}

/** `POST /api/v1/arms/codes`. The code joins one computer. */
export interface ArmCodeResponse {
  v: number
  code: string
  expires_at: string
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
  /** A teammate started this chat with a task. The sidebar lists only the owner's own chats. */
  delegated?: boolean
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

/** `teammate`: a task that another agent's chat gave, or the result that a teammate brings back.
 *  `outside`: what a person outside Polvo wrote, through an extension. Never the owner's. */
export type MessageRole = 'user' | 'assistant' | 'teammate' | 'outside'

/** Where an `outside` message came from: the extension, and the sender's id in that service. */
export interface OutsideSource {
  service: string
  sender: string
}

export interface MessageRecord {
  id: string
  space_id: string
  thread_id: string
  run_id?: string
  role: MessageRole
  /** The teammate's chat that a `teammate` message came from. */
  from_thread_id?: string
  /** How the teammate's turn ended whose result a `teammate` message brings. None for a task. */
  step_outcome?: RunOutcome
  source?: OutsideSource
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

/** A teammate's turn that a chat started with `delegate_task`. */
export interface Delegation {
  run_id: string
  /** The teammate's chat. */
  thread_id: string
  agent_id: string
  /** The first line of the task. */
  title: string
  /** The turn that delegated. */
  parent_run_id: string
  created_at: string
  /** `queued` or `running` while the teammate works, then the outcome. */
  status: string
  outcome?: RunOutcome
}

export interface DelegationsResponse {
  v: number
  space_id: string
  delegations: Delegation[]
}

export type WorkflowStepState = 'waiting' | 'running' | 'done' | 'failed' | 'skipped' | 'cancelled'

/** A step of a workflow run, in the order of the workflow. */
export interface WorkflowStep {
  id: string
  type: string
  depends_on: string[]
  state: WorkflowStepState
  /** Why the step skipped itself. A step skipped only because one before it was has none. */
  skip_reason?: string
  /** Of an `agent_turn`: the teammate. */
  agent_id?: string
  /** Of an `agent_turn`: the first line of its task. Of an `action`: its action. */
  title?: string
  /** The chat of the step's latest turn, once it has started one. */
  thread_id?: string
}

/** A workflow run that a chat started with `run_workflow`. */
export interface WorkflowRun {
  id: string
  /** Of the workflow's file, without `.yaml`. */
  name: string
  state: 'running' | 'done' | 'failed' | 'cancelled'
  /** The turn that started the run. */
  parent_run_id?: string
  /** A stop has not returned yet: no step can be tried again. */
  stopping: boolean
  created_at: string
  /** The full name of the event that started it, such as `slack.dm`. Missing when a chat did. */
  event?: string
  steps: WorkflowStep[]
}

export interface WorkflowRunsResponse {
  v: number
  space_id: string
  runs: WorkflowRun[]
}

export interface WorkflowRunResponse {
  v: number
  space_id: string
  run: WorkflowRun
}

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
  /** Set in a thread snapshot when another chat or a workflow waits for what this turn says. */
  task?: GivenTask
}

/** The task of a turn that another chat gave: stopping the turn takes its result from that chat. */
export interface GivenTask {
  /** The chat that delegated it, or that started the workflow. */
  from_thread_id: string
  workflow_step: boolean
}

/** A picture that a tool call returned. `name` is the file the server keeps for the chat. */
export interface ToolImage {
  name: string
  width: number
  height: number
}

export interface ToolRecord {
  tool_call_id: string
  run_id: string
  name: string
  /** What the agent asked for: an object for almost every tool. */
  input: unknown
  /** What came back, as text to read. */
  output?: string
  is_error?: boolean
  images?: ToolImage[]
  started_at: string
  /** Absent while it runs, and for a call that never ended because its run stopped. */
  finished_at?: string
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
  /** The thread has messages before these. */
  has_older?: boolean
  /** The thread holds text from outside Polvo, in these messages or in others. */
  outside?: boolean
  runs: RunRecord[]
  tools: ToolRecord[]
  file_syncs?: FileSyncRecord[]
  /** What the owner sent while the agent worked, oldest first. */
  queued?: QueuedMessage[]
  context_summary?: ContextSummary
}

/** A message that waits on the server until its chat is free. */
export interface QueuedMessage {
  id: string
  text: string
  created_at: string
  /** The running turn is asked to take it now: it can't be edited or removed. */
  offered?: boolean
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


/** A file that the agent of a chat can read. */
export interface Attachment {
  v: number
  name: string
  /** Where the agent finds it. */
  path: string
}

export interface SendAck {
  v: number
  space_id: string
  request_id: string
  message_id: string
  run_id: string
}

/** The answer to a message for a busy chat: it waits, and no run was started. */
export interface QueuedAck {
  v: number
  space_id: string
  request_id: string
  queued: QueuedMessage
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
  from_thread_id?: string | null
  step_outcome?: RunOutcome | null
  source?: OutsideSource | null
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
  /** Set only for a workflow step that runs in its own chat, which can be open. */
  task?: GivenTask
}

/** All that waits in the chat now. */
export interface QueueChangedData {
  queued: QueuedMessage[]
}

export interface RunStartedData {
  run_id: string
}

export interface ToolStartedData {
  tool_call_id: string
  name: string
  input: unknown
}

export interface ToolFinishedData {
  tool_call_id: string
  is_error: boolean
  output: string
  images?: ToolImage[]
}

export interface RunUsageData {
  input_tokens: number
  output_tokens: number
}

export interface RunFinishedData {
  outcome: RunOutcome
  error?: RunError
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
  | 'agent_files.synced'
  | 'queue.changed'
  | 'agents.changed'
  | 'arms.changed'
  | 'extensions.changed'
  | 'files.changed'
  | 'limits.changed'
  | 'projects.changed'
  | 'tasks.changed'
  | 'workflows.changed'
  | string

export interface EventEnvelope<T = unknown> {
  v: number
  space_id: string
  cursor: number
  thread_id: string
  run_id?: string
  kind: EventKind
  created_at: string
  data: T
}

export type BackendProbeResult =
  | { state: 'authed'; health: HealthResponse }
  | { state: 'unauthed'; passwordSet: boolean }
  | { state: 'absent' }

// ---------------------------------------------------------------------------
// Git spaces, agents, projects, files, history, wiki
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
  /** The attached folder on this machine; none while unbound. */
  path?: string
  branch?: string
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
  /** Only in the history of the space. */
  dirty_count?: number
  ahead: number
  behind: number
  has_remote: boolean
  paused: boolean
  status_hint?: string
  commits: GitCommitSummary[]
}

export interface WikiIndexSummary {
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
  /** Whether the sandboxes of this space reach the network. */
  network: boolean
  is_clone: boolean
  agents: AgentDetail[]
  threads: ThreadInfo[]
  projects: ProjectBindingInfo[]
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
  /** In bytes, only for the root `agents`. */
  size?: number
}

/** `GET /api/v1/folders`: the folders in `path`, for the folder picker. */
export interface FolderListResponse {
  v: number
  /** The folder listed: the one asked for, or its nearest existing parent. */
  path: string
  parent?: string
  folders: { name: string; path: string }[]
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
}

export type SaveFileOutcome =
  | ({ conflict: false } & FileSaveResponse)
  | RevisionConflictResult

// ---------------------------------------------------------------------------
// Provider accounts, service credentials, Git auth, usage
// ---------------------------------------------------------------------------

export interface ProviderAccountInfo {
  id: string
  provider: string
  alias: string
  billing_space_id?: string
  monthly_fee_cents: number
  currency: string
  billing_month?: string
  /** The model ids the account offers. Empty for a Claude Code or Antigravity login. */
  models: string[]
  created_at: string
  updated_at: string
}

/** A model the provider lists for an account's key. */
export interface AvailableModel {
  id: string
  name: string
}

export interface ServiceCredentialInfo {
  id: string
  space_id: string
  alias: string
  /** The environment variable that holds the secret. */
  variable: string
  upstream_origin: string
  scheme: string
  header_name: string
  created_at: string
  updated_at: string
}

/** `in_setup`: the space saved a part and has a webhook address. Nothing can use the extension yet. */
export type ExtensionState = 'not_connected' | 'in_setup' | 'connected'

/** One thing the owner fills in for an extension. `help` is a line to show under it. */
export interface ExtensionFieldInfo {
  key: string
  label: string
  help?: string
}

/** An installed extension, as one space sees it. A secret is never here: `set` says that the space gave it. */
export interface ExtensionInfo {
  id: string
  /** The id, for an extension that cannot be read. */
  title: string
  state: ExtensionState
  /** `prefix`: how a value of it starts, such as `xoxb-`. The page checks it, not the server. */
  credentials: (ExtensionFieldInfo & { set: boolean; optional: boolean; prefix?: string })[]
  settings: (ExtensionFieldInfo & { value: string })[]
  actions: { name: string; description: string }[]
  /** What it can receive, which the owner can turn a workflow on for. The events of schedules are listed with those. */
  events: { name: string; description: string }[]
  /** Whether a service sends its events: it then has an address, and rules on who may start work. */
  takes_webhooks: boolean
  /** Whether the events of the space's schedules are its events too. */
  has_schedules: boolean
  /** Whether the owner can change and remove its connection. */
  removable: boolean
  /** An event cannot start its workflow now. The page of the extension says which and why. */
  events_stuck: boolean
  /** Where the service sends its events, from the first step of the setup on. Missing without a public address of Polvo. */
  webhook_url?: string
  /** When the service last checked that address and passed, with the signing secret that is saved now. */
  webhook_checked_at?: string
  /**
   * A request came to that address with a wrong signature, and none passed yet: the signing secret does not match.
   * A new secret and a passed check clear it.
   */
  webhook_refused_at?: string
  /** How to set it up, step by step. Missing when the extension describes none, or when `setup_error` is there. */
  setup?: ExtensionSetup
  /** Why Polvo cannot use the setup that the extension describes. The extension works all the same. */
  setup_error?: string
  /** Why Polvo cannot read the extension or its connection, or which credential is needed. */
  error?: string
}

/** The words of a setup are plain text: line breaks are kept, and `**bold**` is the only markup. */
export interface ExtensionSetup {
  connect: ExtensionSetupPart[]
  /** The workflow that answers the service's messages. `content` is the extension's own file, for `workflows/<workflow>.yaml`. */
  answer?: { workflow: string; content: string; events: string[] }
  /** What to try once the workflow is on. Empty without `answer`. */
  try: ExtensionSetupTry[]
}

/** A part has `fields`, `address_check` or both, and is done when these are. */
export interface ExtensionSetupPart {
  title: string
  text: string
  /** What it says while Polvo has no public address, so the space can only post. Missing when `text` fits then too. */
  text_without_address?: string
  link?: ExtensionSetupLink
  /** Keys of `credentials` and `settings`. */
  fields: string[]
  /** Done when the service checked the address: `webhook_checked_at`. */
  address_check: boolean
  help?: ExtensionSetupHelp
}

/**
 * With `parameter` there is always `content`: the page adds both to `url`. When `content` has `{{webhook_address}}`, the
 * page puts `webhook_url` there, or takes `content_without_address`, which is always there then.
 */
export interface ExtensionSetupLink {
  label: string
  url: string
  parameter?: string
  content?: string
  content_without_address?: string
}

export interface ExtensionSetupTry {
  title: string
  text: string
  /** The full name, such as `slack.dm`. It is one of `answer.events`. */
  event: string
  until: 'sender_allowed' | 'answered'
  /** Texts to copy, in order. */
  copy: string[]
  help?: ExtensionSetupHelp
}

export interface ExtensionSetupHelp {
  title?: string
  text: string
}

/** What a space saves for an extension. A key that is not sent stays, and an empty text removes it. */
export interface ExtensionConnection {
  credentials?: Record<string, string>
  settings?: Record<string, string>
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
} from './usageTypes'
