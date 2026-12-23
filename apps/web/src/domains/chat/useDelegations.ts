import { useMemo } from 'react'
import { listDelegations, useSpaceData, type Delegation } from '../../api'
import { useListedThreads } from '../backend/useListedThreads'

const NONE: Delegation[] = []
const CHANGES = ['run.queued', 'run.started', 'run.finished']

/** What a chat gave to teammates, and how each turn stands now. */
export function useDelegations(spaceId: string, threadId: string): Delegation[] {
  const load = useMemo(() => (space: string) => listDelegations(space, threadId), [threadId])
  const [loaded] = useSpaceData(spaceId, CHANGES, load)
  const delegations = loaded ?? NONE
  // A teammate's chat is new: the space does not list it yet.
  const chats = useMemo(() => delegations.map((d) => d.thread_id), [delegations])
  useListedThreads(chats)
  return delegations
}
