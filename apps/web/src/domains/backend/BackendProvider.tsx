import { createContext, useEffect } from 'react'
import type { ReactNode } from 'react'
import { listenToSpace, openSpaceStream, probeBackend } from '../../api'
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
  /** The first answer is not there yet, so an empty list says nothing. */
  proposalsLoading: boolean
  /** They did not load, or the space did not say whether it has any: then an empty list says nothing either. */
  proposalsFailed: boolean
  replaceProposal: (proposal: ProposalRecord) => void
  detailError: MappedApiError | null
  error: MappedApiError | null
  /** False until the first sign-in sets the owner's password. */
  passwordSet: boolean
  isSigningIn: boolean
  /** With `code`, the first sign-in: it sets the password. */
  submitSignIn: (password: string, code?: string) => Promise<boolean>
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
  proposalsLoading: false,
  proposalsFailed: false,
  replaceProposal: () => {},
  detailError: null,
  error: null,
  passwordSet: true,
  isSigningIn: false,
  submitSignIn: async () => false,
  refresh: async () => {},
  selectSpace: () => {},
}

export const BackendContext = createContext<BackendContextValue>(defaultBackendContext)

export function BackendProvider({ children }: { children: ReactNode }) {
  const state = useBackendState()
  const { refresh } = state
  const spaceId = state.status === 'authed' ? (state.space?.id ?? null) : null
  useEffect(() => {
    if (!spaceId) return
    let lost = false
    const unlisten = listenToSpace(spaceId, {
      // A stream also ends when its session ends: then show the sign-in screen.
      lost: () => {
        lost = true
        void probeBackend().then((probe) => {
          if (probe.state === 'unauthed') void refresh()
        })
      },
      open: () => {
        if (lost) void refresh()
        lost = false
      },
      event: (event) => {
        if (event.kind === 'projects.changed' || event.kind === 'agents.changed') void refresh()
      },
    })
    const close = openSpaceStream(spaceId)
    return () => {
      unlisten()
      close()
    }
  }, [spaceId, refresh])
  const proposals = useSpaceProposals(state.gitSpace ? spaceId : null)
  return (
    <BackendContext.Provider
      value={{
        ...state,
        projects: state.detail?.projects ?? [],
        proposals: proposals.proposals,
        // Until the space's details are there, nobody knows whether it has proposals to read.
        proposalsLoading: proposals.proposalsLoading || (!!spaceId && state.detail?.id !== spaceId && !state.detailError),
        proposalsFailed: proposals.proposalsFailed || !!state.detailError,
        replaceProposal: proposals.replaceProposal,
      }}
    >
      {children}
    </BackendContext.Provider>
  )
}
