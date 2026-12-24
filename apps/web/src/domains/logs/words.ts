import type { RunOutcome, RunRecord, RunTrace, TraceUsage, TraceUsed } from '../../api'
import { clock, count, dayStart, shortDate, usd } from '../overview/words'

const OUTCOMES: Record<RunOutcome, string> = {
  succeeded: 'Done',
  failed: 'Failed',
  cancelled: 'Stopped',
  interrupted: 'Cut off',
  sandbox_lost: 'Sandbox lost',
}

/** How a turn stands. `tone` picks the colour. */
export function stateOf({ outcome, started_at }: { outcome?: RunOutcome; started_at?: string }) {
  if (!outcome) return started_at ? { word: 'Working', tone: 'working' } : { word: 'Waiting', tone: 'waiting' }
  const tone = outcome === 'succeeded' ? 'done' : outcome === 'cancelled' ? 'stopped' : 'failed'
  return { word: OUTCOMES[outcome], tone }
}

/** `950`, `12.3K` or `1.2M` */
export const tokens = (n: number) => n.toLocaleString('en-US', { notation: 'compact', maximumFractionDigits: 1 })

/** `$1.24`, and two figures of what is less than a cent: `$0.0042`. */
export function money(nanousd: number): string {
  const amount = nanousd / 1e9
  if (amount === 0 || amount >= 0.01) return usd(amount)
  if (amount < 0.0001) return `under ${money(100_000)}`
  return amount.toLocaleString(undefined, { style: 'currency', currency: 'USD', maximumSignificantDigits: 2 })
}

/** What a turn cost, with what is not sure about it. */
export function costWords({ cost_nanousd, estimated, without_cost }: TraceUsed) {
  if (cost_nanousd === undefined) return 'Not reported'
  const known = estimated ? `about ${money(cost_nanousd)}, estimated` : money(cost_nanousd)
  return without_cost ? `${known}, without ${count(without_cost, 'answer')} that came with no price` : known
}

/**
 * Why a turn stopped, for the codes whose message is in the words of a program. The other codes of Polvo (such as
 * `max_turns`, `budget_exceeded` or `network_off`) have a message in plain words, which the chat shows too.
 */
const WHY: Record<string, string> = {
  server_restarted: 'Polvo restarted during this turn. Its time is counted until the last sign of it.',
  sandbox_unavailable: 'The sandbox of the agent did not start.',
  acp_unavailable: 'The program that runs this agent did not start.',
  session_open_failed: 'The agent’s session could not be opened.',
  engine_stopped: 'The agent stopped before it got the message.',
  runtime_stopped: 'The agent stopped without saying how the turn ended.',
  invalid_space: 'The turn could not start with the settings of this space.',
  turn_failed: 'The model stopped with an error.',
  context_full: 'The chat is too long for the model to read.',
  // The message starts with these words itself, except in turns stored by v0.1.15 or older.
  loop_detected: 'The agent was going in circles.',
  sandbox_lost: 'The agent could not use its sandbox.',
}

/** Why a turn stopped: in plain words if Polvo has them, and what else is known. One of the two can be missing. */
export function whyStopped({ code, message }: NonNullable<RunRecord['error']>) {
  // The words say this already. What can follow it, about an action, they do not.
  const more = code === 'server_restarted' ? message.replace('Server restarted while run was active', '') : message
  const words = WHY[code] ?? (more.trim() ? undefined : 'It did not say why.')
  const saysItself = words && more.startsWith(words.replace(/\.$/, ':'))
  return { words: saysItself ? undefined : words, more: more.trim() }
}

/** What one answer of a model used, such as `1.8K tokens in (1.2K from cache), 210 out`. */
export function usageWords({ input_tokens, output_tokens, cache_read_tokens, cache_write_tokens }: TraceUsage) {
  const cache = [
    cache_read_tokens && `${tokens(cache_read_tokens)} from cache`,
    cache_write_tokens && `${tokens(cache_write_tokens)} written to it`,
  ].filter(Boolean)
  return `${tokens(input_tokens)} tokens in${cache.length ? ` (${cache.join(', ')})` : ''}, ${tokens(output_tokens)} out`
}

/** The cost of one answer. */
export function priceWords({ cost_nanousd, cost_provenance }: TraceUsage) {
  if (cost_nanousd === undefined) return 'no price'
  return cost_provenance === 'estimated' ? `about ${money(cost_nanousd)}` : money(cost_nanousd)
}

/** `Today`, `Yesterday` or `Wed 16 Dec` */
export function dayOf(at: number, now: number) {
  if (at >= dayStart(now).getTime()) return 'Today'
  return at >= dayStart(now, -1).getTime() ? 'Yesterday' : shortDate(new Date(at))
}

export const dayAndClock = (at: number, now: number) => `${dayOf(at, now)} ${clock(new Date(at))}`

/** How far into the turn something happened: `+0:07`, or `+1:02:07` after an hour. The sign tells it from a clock. */
export function sinceStart(ms: number) {
  const seconds = Math.max(0, Math.floor(ms / 1000))
  const two = (n: number) => String(n).padStart(2, '0')
  const [hours, minutes] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60]
  return `+${hours ? `${hours}:${two(minutes)}` : minutes}:${two(seconds % 60)}`
}

/** What a trace had no room for, such as `120 tool calls and 3 messages`. Empty if it holds all. */
export function leftOutWords({ messages, tools, teammate_turns, usage }: RunTrace['left_out']) {
  const parts = [
    tools && count(tools, 'tool call'),
    messages && count(messages, 'message'),
    teammate_turns && count(teammate_turns, 'turn of teammates', 'turns of teammates'),
    usage && count(usage, 'answer of a model', 'answers of a model'),
  ].filter((part): part is string => !!part)
  return new Intl.ListFormat('en').format(parts)
}

const MOST_LINES = 12
const MOST_SIGNS = 900

/** The part of a long text that shows at first. Null if all of it does. */
export function firstPart(text: string): string | null {
  let end = -1
  for (let line = 0; line < MOST_LINES; line++) {
    end = text.indexOf('\n', end + 1)
    if (end < 0) break
  }
  if (end < 0 || end > MOST_SIGNS) end = MOST_SIGNS
  // A few words more are not worth a button.
  if (text.length - end < 120 && text.slice(end).split('\n').length < 4) return null
  // Not through the middle of an emoji.
  return text.slice(0, end).replace(/[\uD800-\uDBFF]$/, '')
}
