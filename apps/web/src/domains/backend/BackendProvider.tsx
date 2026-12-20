import { createContext, useEffect } from 'react'
import type { ReactNode } from 'react'
import { listenToSpace, openSpaceStream } from '../../api'
import type {
  HealthResponse,
  MappedApiError,
  ProjectBindingInfo,
  ProposalRecord,
  SpaceDetailResponse,
  SpaceInfo,
  ThreadInfo,
} from '../../api'
import { useSpaceProposals } from '../proposals/useSpaceProposals'
import { useBackendState } from './useBackendState'

export type BackendStatus = 'checking' | 'absent' | 'unauthed' | 'authed'

export interface BackendContextValue {
  status: BackendStatus
  health: HealthResponse | null
  spaces: SpaceInfo[]
  space: SpaceInfo | null
  thread: ThreadInfo | null
  detail: SpaceDetailResponse | null
  projects: ProjectBindingInfo[]
  gitSpace: boolean
  proposals: ProposalRecord[]
  replaceProposal: (proposal: ProposalRecord) => void
  detailError: MappedApiError | null
  error: MappedApiError | null
  isPairing: boolean
  submitPairCode: (code: string) => Promise<boolean>
  refresh: () => Promise<void>
  selectSpace: (id: string) => void
}

const defaultBackendContext: BackendContextValue = {
  status: 'absent',
  health: null,
  spaces: [],
  space: null,
  thread: null,
  detail: null,
  projects: [],
  gitSpace: false,
  proposals: [],
  replaceProposal: () => {},
  detailError: null,
  error: null,
  isPairing: false,
  submitPairCode: async () => false,
  refresh: async () => {},
  selectSpace: () => {},
}

export const BackendContext = createContext<BackendContextValue>(defaultBackendContext)

export function BackendProvider({ children }: { children: ReactNode }) {
  const state = useBackendState()
  const { detail, refresh } = state
  const spaceId = state.status === 'authed' ? (state.space?.id ?? null) : null
  // The server watches the projects that a space has when its stream opens.
  const projects =
    detail?.id === spaceId ? detail.projects.filter((p) => p.bound).map((p) => p.id).join() : ''
  useEffect(() => {
    if (!spaceId) return
    let lost = false
    const unlisten = listenToSpace(spaceId, {
      lost: () => (lost = true),
      open: () => {
        if (lost) void refresh()
        lost = false
      },
    })
    const close = openSpaceStream(spaceId)
    return () => {
      unlisten()
      close()
    }
  }, [spaceId, projects, refresh])
  const proposals = useSpaceProposals(state.gitSpace ? spaceId : null)
  return (
    <BackendContext.Provider
      value={{
        ...state,
        projects: state.detail?.projects ?? [],
        proposals: proposals.proposals,
        replaceProposal: proposals.replaceProposal,
      }}
    >
      {children}
    </BackendContext.Provider>
  )
}
