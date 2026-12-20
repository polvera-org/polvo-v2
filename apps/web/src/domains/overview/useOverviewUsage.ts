import { useContext } from 'react'
import { BackendContext } from '../backend/BackendProvider'
import { useSpaceUsage } from './useSpaceUsage'

export function useOverviewUsage(fee: number) {
  const live = useContext(BackendContext)
  const liveUsage = useSpaceUsage(live.status === 'authed' ? (live.space?.id ?? null) : null)
  const inputTokens = liveUsage ? liveUsage.total_input_tokens : 0
  const outputTokens = liveUsage ? liveUsage.total_output_tokens : 0
  const cacheTokens = liveUsage
    ? (liveUsage.total_cache_read_tokens ?? 0) + (liveUsage.total_cache_write_tokens ?? 0)
    : 0
  const tokens = liveUsage ? inputTokens + outputTokens + cacheTokens : 0
  const monthCost = liveUsage?.month_reported_cost_nanousd ?? liveUsage?.total_reported_cost_nanousd ?? 0
  const charges = liveUsage ? monthCost / 1_000_000_000 : 0
  const effectiveFee = liveUsage ? liveUsage.monthly_subscription_cents / 100 : fee
  const month = new Date().toLocaleDateString('en-US', { month: 'long', year: 'numeric' })
  return {
    liveUsage,
    inputTokens,
    outputTokens,
    cacheTokens,
    tokens,
    charges,
    effectiveFee,
    month,
    costPartial: Boolean(liveUsage?.cost_partial),
  }
}
