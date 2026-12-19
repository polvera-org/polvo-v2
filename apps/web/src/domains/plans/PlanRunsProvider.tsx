import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react'
import type { ReactNode } from 'react'
import { listPlanRuns, type PlanRunSnapshot } from '../../api'
import { LiveBackendContext } from '../chat/LiveBackendProvider'

export type PlanRunsContextValue = {
  live: boolean
  spaceId: string | null
  runs: PlanRunSnapshot[]
  refresh: () => Promise<void>
}

const defaultPlanRuns: PlanRunsContextValue = {
  live: false,
  spaceId: null,
  runs: [],
  refresh: async () => {},
}

export const PlanRunsContext = createContext<PlanRunsContextValue>(defaultPlanRuns)

export function usePlanRunsContext() {
  return useContext(PlanRunsContext)
}

export function PlanRunsProvider({ children }: { children: ReactNode }) {
  const backend = useContext(LiveBackendContext)
  const spaceId = backend.status === 'authed' ? (backend.space?.id ?? null) : null
  const live = Boolean(spaceId)
  const [runs, setRuns] = useState<PlanRunSnapshot[]>([])

  const refresh = useCallback(async () => {
    if (!spaceId) {
      setRuns([])
      return
    }
    try {
      const listed = await listPlanRuns(spaceId)
      setRuns(listed.runs)
      const known = new Set((backend.space?.threads ?? []).map((thread) => thread.id))
      const missingChild = listed.runs.some((run) =>
        run.nodes.some((node) => node.child_thread_id && !known.has(node.child_thread_id)),
      )
      if (missingChild) await backend.refresh()
    } catch {
      // Keep the last successful snapshot list if a poll fails.
    }
  }, [backend.refresh, backend.space?.threads, spaceId])

  useEffect(() => {
    void refresh()
  }, [refresh])

  useEffect(() => {
    if (!spaceId) return
    const active = runs.some((run) => run.status === 'running')
    const timer = window.setInterval(() => void refresh(), active ? 700 : 4000)
    return () => window.clearInterval(timer)
  }, [refresh, runs, spaceId])

  const value = useMemo(() => ({ live, spaceId, runs, refresh }), [live, spaceId, runs, refresh])
  return <PlanRunsContext.Provider value={value}>{children}</PlanRunsContext.Provider>
}
