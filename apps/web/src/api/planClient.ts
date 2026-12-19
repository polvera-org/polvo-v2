import { requestJson } from './client'
import type {
  DispatchPlanRequest,
  PlanRunListQuery,
  PlanRunListResponse,
  PlanRunSnapshot,
} from './planTypes'

function plansPath(spaceId: string, query?: PlanRunListQuery): string {
  const params = new URLSearchParams()
  if (query?.source_path) params.set('source_path', query.source_path)
  if (query?.parent_thread_id) params.set('parent_thread_id', query.parent_thread_id)
  const qs = params.toString()
  const base = `/api/v1/spaces/${encodeURIComponent(spaceId)}/plans`
  return qs ? `${base}?${qs}` : base
}

export async function listPlanRuns(
  spaceId: string,
  query?: PlanRunListQuery,
): Promise<PlanRunListResponse> {
  return requestJson<PlanRunListResponse>(plansPath(spaceId, query), { method: 'GET' })
}

export async function getPlanRun(spaceId: string, planRunId: string): Promise<PlanRunSnapshot> {
  return requestJson<PlanRunSnapshot>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/plans/${encodeURIComponent(planRunId)}`,
    { method: 'GET' },
  )
}

export async function dispatchPlan(
  spaceId: string,
  req: DispatchPlanRequest,
): Promise<PlanRunSnapshot> {
  return requestJson<PlanRunSnapshot>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/plans/dispatch`,
    { method: 'POST', body: JSON.stringify(req) },
  )
}

export async function cancelPlanRun(spaceId: string, planRunId: string): Promise<PlanRunSnapshot> {
  return requestJson<PlanRunSnapshot>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/plans/${encodeURIComponent(planRunId)}/cancel`,
    { method: 'POST' },
  )
}

export async function retryPlanNode(
  spaceId: string,
  planRunId: string,
  nodeId: string,
  graphRevision?: number,
): Promise<PlanRunSnapshot> {
  return requestJson<PlanRunSnapshot>(
    `/api/v1/spaces/${encodeURIComponent(spaceId)}/plans/${encodeURIComponent(planRunId)}/nodes/${encodeURIComponent(nodeId)}/retry`,
    { method: 'POST', body: JSON.stringify({ graph_revision: graphRevision }) },
  )
}
