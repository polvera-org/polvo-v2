import type { MessageRecord, RunRecord, ToolRecord } from './types'

/** Answer of `GET …/runs/{run_id}/trace`: what is stored about one turn. */
export interface RunTrace {
  v: number
  space_id: string
  turn: RunRecord
  /** What was asked and what the agent said, oldest first. */
  messages: TraceMessage[]
  /** In the order they started. */
  tools: TraceToolCall[]
  /** Oldest first: one for each answer of a model, or one for the whole turn, as the harness reports it. */
  usage: TraceUsage[]
  /** The turns that this one gave to teammates, oldest first. Each has a trace of its own. */
  teammate_turns: TraceTeammateTurn[]
  /** How many earlier entries of each list are not in the answer, which has a bound. */
  left_out: { messages: number; tools: number; usage: number; teammate_turns: number }
}

export interface TraceMessage extends MessageRecord {
  /** The answer was too big to hold all of the text. */
  cut?: boolean
}

export interface TraceToolCall extends ToolRecord {
  /** The answer was too big to hold all of the input, which is then `null`, or of the output. */
  cut?: boolean
}

export type CostProvenance = 'reported' | 'estimated' | 'unknown'

export interface TraceUsage {
  model: string
  provider: string
  account_alias: string
  input_tokens: number
  output_tokens: number
  cache_read_tokens: number
  cache_write_tokens: number
  cost_nanousd?: number
  cost_provenance: CostProvenance
  /** When the answer had ended. There is no start. */
  at: string
}

export interface TraceTeammateTurn extends RunRecord {
  /** The title of the teammate's chat. */
  title: string
}
