import { useCallback, useEffect, useRef, useState } from 'react'
import { getEventRules, listenToSpace, type EventRules } from '../../api'
import { alone, changing } from './drafts'

/** The first two can change whether a workflow that is on can still start. The last says that an event came. */
export const CHANGES = ['files.changed', 'agents.changed', 'extensions.changed']

export type Rules = {
  rules: EventRules | undefined
  /** Why nothing could be loaded. */
  error: string | undefined
  load: () => Promise<void>
  busy: boolean
  /**
   * Sends one change and shows its answer. Gives back why it failed, if it did. `next` finds what gets the
   * focus when the button that asked is gone; without it that is the heading of its section.
   */
  change: (request: () => Promise<EventRules>, next?: () => HTMLElement | null | undefined) => Promise<Error | undefined>
}

const errorOf = (err: unknown) => (err instanceof Error ? err : new Error('Polvo did not answer.'))

/** The rules for the events of a connected extension. They follow the files and the agents of the space. */
export function useEventRules(spaceId: string, id: string): Rules {
  const [rules, setRules] = useState<EventRules>()
  const [error, setError] = useState<string>()
  const [busy, setBusy] = useState(false)
  // The last request that may show its answer: one that was asked before a change would show what was there before it.
  const last = useRef(0)
  const lock = `${id}/events`

  const load = useCallback(async () => {
    let running
    while ((running = changing(spaceId, lock))) await running
    const mine = ++last.current
    try {
      const next = await getEventRules(spaceId, id)
      if (mine !== last.current) return
      setRules(next)
      setError(undefined)
    } catch (err) {
      if (mine === last.current) setError(errorOf(err).message)
    }
  }, [spaceId, id, lock])

  useEffect(() => {
    void load()
    return listenToSpace(spaceId, {
      open: () => void load(),
      event: (event) => {
        if (CHANGES.includes(event.kind)) void load()
      },
    })
  }, [spaceId, load])

  // A change can take away the button that asked for it: the focus then goes on from there.
  const asked = useRef<{ from: HTMLElement; heading?: HTMLElement | null; next?: () => HTMLElement | null | undefined }>(
    undefined,
  )
  useEffect(() => {
    if (busy || !asked.current) return
    const { from, heading, next } = asked.current
    asked.current = undefined
    if (document.activeElement !== document.body) return
    if (next && !from.isConnected) next()?.focus()
    else (from.isConnected ? from : heading)?.focus({ preventScroll: true })
  }, [busy])

  async function change(request: () => Promise<EventRules>, next?: () => HTMLElement | null | undefined) {
    const sent = alone(spaceId, lock, request)
    if (!sent) return new Error('Polvo is still saving the last change. Try again in a moment.')
    last.current++
    const from = document.activeElement
    if (from instanceof HTMLElement) {
      asked.current = { from, heading: from.closest('section')?.querySelector('h3'), next }
    }
    setBusy(true)
    try {
      setRules(await sent)
    } catch (err) {
      void load()
      return errorOf(err)
    } finally {
      setBusy(false)
    }
  }

  return { rules, error, load, busy, change }
}
