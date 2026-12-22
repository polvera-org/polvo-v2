import { createContext, useContext, useMemo } from 'react'
import type { ReactNode } from 'react'
import { listPlanRuns, useSpaceData, type PlanRunSnapshot } from '../../api'
import { BackendContext } from '../backend/BackendProvider'
import { useListedThreads } from '../backend/useListedThreads'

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
  const spaceId = backend.status === 'authed' ? (backend.space?.id ?? null) : null
  const [loaded] = useSpaceData(spaceId, CHANGES, load)
  const runs = loaded ?? NONE

  // A step of a plan starts a chat that the space does not list yet.
  const chats = useMemo(() => runs.flatMap((run) => run.nodes.map((node) => node.child_thread_id)), [runs])
  useListedThreads(chats)

  const value = useMemo(() => ({ live: Boolean(spaceId), spaceId, runs }), [spaceId, runs])
  return <PlanRunsContext.Provider value={value}>{children}</PlanRunsContext.Provider>
}
