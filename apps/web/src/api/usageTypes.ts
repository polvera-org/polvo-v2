export interface UsageRecord {
  dedupe_key: string
  space_id: string
  agent_id: string
  thread_id: string
  run_id: string
  provider: string
  account_alias: string
  served_model: string
  input_tokens: number
  output_tokens: number
  cache_read_tokens: number
  cache_write_tokens: number
  cost_nanousd?: number
  cost_provenance: string
  created_at: string
}

export interface OverviewAgentActivity {
  agent_id: string
  thread_id: string
  run_id: string
  status: string
  started_at?: string | null
  task: string
}

export interface SpaceUsageSummaryResponse {
  v: number
  space_id: string
  total_input_tokens: number
  total_output_tokens: number
  total_cache_read_tokens?: number
  total_cache_write_tokens?: number
  total_reported_cost_nanousd: number
  monthly_subscription_cents: number
  month_reported_cost_nanousd?: number
  cost_partial?: boolean
  active_runs: number
  as_of?: string
  timezone?: string
  month_start?: string
  month_end?: string
  active_agents?: OverviewAgentActivity[]
  waiting_agents?: OverviewAgentActivity[]
  records: UsageRecord[]
}
