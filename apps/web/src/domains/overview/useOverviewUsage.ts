import { useContext, useEffect, useState } from 'react'
import { LiveBackendContext } from '../chat/LiveChatPane'
import { getSpaceUsage, type SpaceUsageSummaryResponse } from '../../api'

export function useOverviewUsage(fee: number, demo: boolean) {
  const live = useContext(LiveBackendContext)
  const [liveUsage, setLiveUsage] = useState<SpaceUsageSummaryResponse | null>(null)
  useEffect(() => {
    if (live.status !== 'authed' || !live.space) {
      setLiveUsage(null)
      return
    }
    let cancelled = false
    void getSpaceUsage(live.space.id)
      .then((res) => {
        if (!cancelled) setLiveUsage(res)
      })
      .catch(() => {
        if (!cancelled) setLiveUsage(null)
      })
    return () => {
      cancelled = true
    }
  }, [live.status, live.space])
  const inputTokens = liveUsage ? liveUsage.total_input_tokens : demo ? 96_200 : 0
  const outputTokens = liveUsage ? liveUsage.total_output_tokens : demo ? 32_300 : 0
  const tokens = liveUsage ? inputTokens + outputTokens : demo ? 128_450 : 0
  const charges = liveUsage ? liveUsage.total_reported_cost_nanousd / 1_000_000_000 : demo ? 4.25 : 0
  const effectiveFee = liveUsage ? liveUsage.monthly_subscription_cents / 100 : fee
  const month = new Date().toLocaleDateString('en-US', { month: 'long', year: 'numeric' })
  return { liveUsage, inputTokens, outputTokens, tokens, charges, effectiveFee, month }
}