import { useContext, useEffect, useState } from 'react'
import { LiveBackendContext } from '../chat/LiveChatPane'
import { getSpaceUsage, type SpaceUsageSummaryResponse } from '../../api'
import type { Agent } from '../../shared/model'
import { applyLiveActivity } from './overviewActivity'

export function useLiveAgentStatus(agents: Agent[], spaceId: string): Agent[] {
  const live = useContext(LiveBackendContext)
  const [usage, setUsage] = useState<SpaceUsageSummaryResponse | null>(null)
  useEffect(() => {
    if (live.status !== 'authed' || !spaceId) {
      setUsage(null)
      return
    }
    let cancelled = false
    const load = () => {
      void getSpaceUsage(spaceId)
        .then((res) => {
          if (!cancelled) setUsage(res)
        })
        .catch(() => {
          if (!cancelled) setUsage(null)
        })
    }
    load()
    const timer = window.setInterval(load, 4000)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [live.status, spaceId])
  return applyLiveActivity(agents, usage)
}
