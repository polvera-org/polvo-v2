import { createContext, useContext, useEffect, useMemo, useRef } from 'react'
import type { ReactNode } from 'react'
import { listPlanRuns, useSpaceData, type PlanRunSnapshot } from '../../api'
import { BackendContext } from '../backend/BackendProvider'

export type PlanRunsContextValue = {
  live: boolean
  spaceId: string | null
  runs: PlanRunSnapshot[]
}

const NONE: PlanRunSnapshot[] = []
const CHANGES = ['plans.changed']
const load = async (spaceId: string) => (await listPlanRuns(spaceId)).runs

export const PlanRunsContext = createContext<PlanRunsContextValue>({
  live: false,
  spaceId: null,
  runs: NONE,
})

export function usePlanRunsContext() {
  return useContext(PlanRunsContext)
}

export function PlanRunsProvider({ children }: { children: ReactNode }) {
  const backend = useContext(BackendContext)
  const { refresh } = backend
  const spaceId = backend.status === 'authed' ? (backend.space?.id ?? null) : null
  const threads = backend.space?.threads
  const [loaded] = useSpaceData(spaceId, CHANGES, load)
  const runs = loaded ?? NONE
  const requestedChildren = useRef(new Set<string>())

  // A step of a plan starts a chat that the space does not list yet.
  useEffect(() => {
    const known = new Set([...(threads ?? []).map((thread) => thread.id), ...requestedChildren.current])
    const unseen = runs
      .flatMap((run) => run.nodes.map((node) => node.child_thread_id))
      .filter((id): id is string => typeof id === 'string' && !known.has(id))
    if (!unseen.length) return
    for (const id of unseen) requestedChildren.current.add(id)
    void refresh()
  }, [refresh, runs, threads])

  const value = useMemo(() => ({ live: Boolean(spaceId), spaceId, runs }), [spaceId, runs])
  return <PlanRunsContext.Provider value={value}>{children}</PlanRunsContext.Provider>
}
