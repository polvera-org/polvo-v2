export type PlanNodeRuntimeState =
  | 'blocked'
  | 'ready'
  | 'running'
  | 'succeeded'
  | 'failed'
  | 'skipped'
  | 'cancelled'
  | string

export interface PlanNodeSnapshot {
  node_id: string
  phase: string
  agent_id: string
  title: string
  detail?: string
  artifact?: string
  depends_on: string[]
  state: PlanNodeRuntimeState
  child_thread_id?: string
  child_run_id?: string
  attempt_id?: string
  depth: number
  ancestry: string[]
}

export interface PlanRunSnapshot {
  v: number
  plan_run_id: string
  space_id: string
  operation_id: string
  parent_thread_id?: string
  parent_run_id?: string
  dispatcher_agent_id: string
  root_agent_id: string
  parent_agent_id?: string
  ancestry: string[]
  depth: number
  source_path?: string
  source_revision: string
  title?: string
  goal?: string
  graph_revision: number
  status: string
  nodes: PlanNodeSnapshot[]
  revisions?: PlanRevisionSnapshot[]
  created_at: string
  updated_at: string
}

export interface PlanRevisionSnapshot {
  graph_revision: number
  operation_id: string
  reason: string
  created_at: string
}

export interface PlanRunListQuery {
  source_path?: string
  parent_thread_id?: string
}

export interface PlanRunListResponse {
  v: number
  space_id: string
  runs: PlanRunSnapshot[]
}

export interface DispatchPlanRequest {
  operation_id: string
  parent_thread_id?: string
  parent_run_id?: string
  dispatcher_agent_id?: string
  source_path?: string
  source?: string
  goal?: string
  title?: string
}
