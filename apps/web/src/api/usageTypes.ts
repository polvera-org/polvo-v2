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

/** One limit of a subscription, as its provider last reported it. */
export interface LimitWindow {
  /** The models it is for. Missing if it is for all of them. */
  models?: string
  period: 'five_hours' | 'week' | 'month'
  /** 0 to 100. */
  used_percent: number
  resets_at?: string
  read_at: string
}

export interface AccountLimits {
  provider: string
  alias: string
  windows: LimitWindow[]
}

/** What a space used since `month_start`, and who works now. */
export interface SpaceUsageSummaryResponse {
  v: number
  space_id: string
  month_start: string
  /** The accounts that answered since then. */
  accounts: AccountUsage[]
  /** The limits of every account that has a reading. */
  limits: AccountLimits[]
  active_agents: OverviewAgentActivity[]
  waiting_agents: OverviewAgentActivity[]
}
