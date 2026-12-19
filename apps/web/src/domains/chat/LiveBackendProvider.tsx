import { createContext } from 'react'
import type { ReactNode } from 'react'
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
import { useLiveBackendState } from './useLiveBackendState'

export type BackendStatus = 'checking' | 'absent' | 'unauthed' | 'authed'

export interface LiveBackendContextValue {
  status: BackendStatus
  health: HealthResponse | null
  spaces: SpaceInfo[]
  space: SpaceInfo | null
  thread: ThreadInfo | null
  detail: SpaceDetailResponse | null
  projects: ProjectBindingInfo[]
  gitSpace: boolean
  proposals: ProposalRecord[]
  refreshProposals: () => Promise<void>
  replaceProposal: (proposal: ProposalRecord) => void
  detailError: MappedApiError | null
  error: MappedApiError | null
  isPairing: boolean
  submitPairCode: (code: string) => Promise<boolean>
  refresh: () => Promise<void>
  selectSpace: (id: string) => void
}

const defaultBackendContext: LiveBackendContextValue = {
  status: 'absent',
  health: null,
  spaces: [],
  space: null,
  thread: null,
  detail: null,
  projects: [],
  gitSpace: false,
  proposals: [],
  refreshProposals: async () => {},
  replaceProposal: () => {},
  detailError: null,
  error: null,
  isPairing: false,
  submitPairCode: async () => false,
  refresh: async () => {},
  selectSpace: () => {},
}

export const LiveBackendContext = createContext<LiveBackendContextValue>(defaultBackendContext)

export function LiveBackendProvider({ children }: { children: ReactNode }) {
  const state = useLiveBackendState()
  const proposalSpaceId =
    state.status === 'authed' && state.gitSpace ? (state.space?.id ?? null) : null
  const proposals = useSpaceProposals(proposalSpaceId)
  return (
    <LiveBackendContext.Provider
      value={{
        ...state,
        projects: state.detail?.projects ?? [],
        proposals: proposals.proposals,
        refreshProposals: proposals.refresh,
        replaceProposal: proposals.replaceProposal,
      }}
    >
      {children}
    </LiveBackendContext.Provider>
  )
}
