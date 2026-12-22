export interface OverviewAgentActivity {
  agent_id: string
  thread_id: string
  run_id: string
  status: string
  started_at?: string | null
  task: string
}

/** What a space used since `month_start`, and who works now. */
export interface SpaceUsageSummaryResponse {
  v: number
  space_id: string
  month_start: string
  /** Input that did not come from the cache or go into it. The three token counts add up. */
  month_new_input_tokens: number
  month_cache_tokens: number
  month_output_tokens: number
  month_reported_cost_nanousd: number
  /** Pay-per-use providers with a response this month that came without a cost. */
  providers_without_cost: string[]
  active_runs: number
  active_agents: OverviewAgentActivity[]
  waiting_agents: OverviewAgentActivity[]
}
