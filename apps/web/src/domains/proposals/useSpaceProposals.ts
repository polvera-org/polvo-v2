import { useCallback, useEffect, useRef, useState } from 'react'
import {
  listProposals,
  subscribeSpaceEvents,
  type ProposalRecord,
} from '../../api'

export function useSpaceProposals(spaceId: string | null) {
  const [proposals, setProposals] = useState<ProposalRecord[]>([])
  const spaceRef = useRef(spaceId)
  spaceRef.current = spaceId

  const refresh = useCallback(async () => {
    const id = spaceRef.current
    if (!id) {
      setProposals([])
      return
    }
    try {
      const listed = await listProposals(id)
      if (spaceRef.current === id) setProposals(listed.proposals)
    } catch {
      // Keep the last successful list so a transient error does not hide pending cards.
    }
  }, [])

  const replaceProposal = useCallback((next: ProposalRecord) => {
    setProposals((prev) => {
      const found = prev.some((item) => item.id === next.id)
      return found ? prev.map((item) => (item.id === next.id ? next : item)) : [...prev, next]
    })
  }, [])

  useEffect(() => {
    if (!spaceId) {
      setProposals([])
      return
    }
    setProposals([])
    void refresh()
    let timer = 0
    const unsubscribe = subscribeSpaceEvents({
      spaceId,
      afterCursor: 0,
      onEvent: (event) => {
        if (event.kind !== 'proposal.created' && event.kind !== 'proposal.resolved') return
        window.clearTimeout(timer)
        timer = window.setTimeout(() => {
          void refresh()
        }, 40)
      },
    })
    const onFocus = () => {
      void refresh()
    }
    window.addEventListener('focus', onFocus)
    return () => {
      window.clearTimeout(timer)
      unsubscribe()
      window.removeEventListener('focus', onFocus)
    }
  }, [refresh, spaceId])

  return { proposals, refresh, replaceProposal }
}
