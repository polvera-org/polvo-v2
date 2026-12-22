export interface OverviewAgentActivity {
  agent_id: string
  thread_id: string
  run_id: string
  status: string
  started_at?: string | null
  task: string
}

/** What an account did for a space this month. */
export interface AccountUsage {
  provider: string
  alias: string
  turns: number
  /** What the replies said they cost. Missing if none did. */
  cost_nanousd?: number
  /** The turns with a reply that did not say what it cost. */
  turns_without_cost: number
}

/** What a space used since `month_start`, and who works now. */
export interface SpaceUsageSummaryResponse {
  v: number
  space_id: string
  month_start: string
  /** The accounts that answered since then. */
  accounts: AccountUsage[]
  active_agents: OverviewAgentActivity[]
  waiting_agents: OverviewAgentActivity[]
}
