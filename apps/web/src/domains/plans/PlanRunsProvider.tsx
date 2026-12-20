import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { listPlanRuns, type PlanRunSnapshot } from '../../api'
import { BackendContext } from '../backend/BackendProvider'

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

function sameRuns(a: PlanRunSnapshot[], b: PlanRunSnapshot[]) {
  return JSON.stringify(a) === JSON.stringify(b)
}

export function usePlanRunsContext() {
  return useContext(PlanRunsContext)
}

export function PlanRunsProvider({ children }: { children: ReactNode }) {
  const backend = useContext(BackendContext)
  const spaceId = backend.status === 'authed' ? (backend.space?.id ?? null) : null
  const live = Boolean(spaceId)
  const [runs, setRuns] = useState<PlanRunSnapshot[]>([])
  const requestedChildren = useRef(new Set<string>())

  const refresh = useCallback(async () => {
    if (!spaceId) {
      setRuns([])
      return
    }
    try {
      const listed = await listPlanRuns(spaceId)
      setRuns((prev) => (sameRuns(prev, listed.runs) ? prev : listed.runs))
      const known = new Set((backend.space?.threads ?? []).map((thread) => thread.id))
      const missing = listed.runs.flatMap((run) =>
        run.nodes
          .map((node) => node.child_thread_id)
          .filter((id): id is string => typeof id === 'string' && !known.has(id)),
      )
      const unseen = missing.filter((id) => !requestedChildren.current.has(id))
      if (unseen.length) {
        for (const id of unseen) requestedChildren.current.add(id)
        await backend.refresh()
      }
    } catch {
      // Keep the last successful snapshot list if a poll fails.
    }
  }, [backend.refresh, backend.space?.threads, spaceId])

  useEffect(() => {
    requestedChildren.current = new Set()
  }, [spaceId])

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
