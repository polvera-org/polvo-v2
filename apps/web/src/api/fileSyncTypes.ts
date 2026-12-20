export type FileSyncKind = 'memory' | 'skill' | 'identity' | 'other'
export type FileSyncAction =
  | 'added'
  | 'saved'
  | 'deleted'
  | 'unassigned'
  | 'proposed'
  | 'not_saved'

export interface FileSyncItem {
  kind: FileSyncKind
  action: FileSyncAction
  path: string
  /** Only for `not_saved`. */
  reason?: string
  /** Only for `not_saved`: where the agent's version was kept. */
  draft?: string
}

/** Data of an `agent_files.synced` event; the snapshot lists the same data per run. */
export interface AgentFilesSyncedData {
  agent_id: string
  items: FileSyncItem[]
}

export interface FileSyncRecord extends AgentFilesSyncedData {
  run_id: string
}
