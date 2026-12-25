import { useCallback, useEffect, useRef, useState } from 'react'
import { getEventRules, listenToSpace, listSchedules, type EventRules, type Schedule } from '../../api'
import { alone, changing } from './drafts'

/** The first two can change whether a workflow that is on can still start. The last says that an event came. */
export const CHANGES = ['files.changed', 'agents.changed', 'extensions.changed']

/** Something that the space saved: it follows the space, and one change of it is sent at a time. */
export type Followed<T> = {
  saved: T | undefined
  /** Why nothing could be loaded. */
  error: string | undefined
  load: () => Promise<void>
  busy: boolean
  /**
   * Sends one change and shows its answer. Gives back why it failed, if it did. `next` finds what gets the
   * focus when the button that asked is gone; without it that is the heading of its section.
   */
  change: (request: () => Promise<T>, next?: () => HTMLElement | null | undefined) => Promise<Error | undefined>
}

export type Rules = Omit<Followed<EventRules>, 'saved'> & { rules: EventRules | undefined }

/** The rules for the events of a connected extension. They follow the files and the agents of the space. */
export function useEventRules(spaceId: string, id: string): Rules {
  const get = useCallback(() => getEventRules(spaceId, id), [spaceId, id])
  const { saved: rules, ...rest } = useFollowed(spaceId, `${id}/events`, get)
  return { rules, ...rest }
}

/** The schedules of the space, or none for an extension that has no schedules. */
export function useSchedules(spaceId: string, has: boolean, { load }: Rules): Followed<Schedule[]> {
  const get = useCallback(async () => {
    if (!has) return []
    const schedules = await listSchedules(spaceId)
    // A schedule goes together with its rules. Without this the page could show the rules of one that is gone.
    await load()
    return schedules
  }, [spaceId, has, load])
  return useFollowed(spaceId, 'schedules', get)
}

const errorOf = (err: unknown) => (err instanceof Error ? err : new Error('Polvo did not answer.'))

/** `lock` names what is saved: no two changes of it run at once. */
function useFollowed<T>(spaceId: string, lock: string, get: () => Promise<T>): Followed<T> {
  const [saved, setSaved] = useState<T>()
  const [error, setError] = useState<string>()
  const [busy, setBusy] = useState(false)
  // Requests are numbered as they are asked. An answer shows unless a later one did: files can change faster than
  // Polvo answers, and only the last request of all could then show nothing for long.
  const last = useRef(0)
  const shown = useRef(0)

  const load = useCallback(async () => {
    let running
    while ((running = changing(spaceId, lock))) await running
    const mine = ++last.current
    try {
      const next = await get()
      if (mine < shown.current) return
      shown.current = mine
      setSaved(next)
      setError(undefined)
    } catch (err) {
      if (mine === last.current) setError(errorOf(err).message)
    }
  }, [spaceId, lock, get])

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

  async function change(request: () => Promise<T>, next?: () => HTMLElement | null | undefined) {
    const sent = alone(spaceId, lock, request)
    if (!sent) return new Error('Polvo is still saving the last change. Try again in a moment.')
    // What was asked before the change would show what was there before it.
    shown.current = ++last.current
    const from = document.activeElement
    if (from instanceof HTMLElement) {
      asked.current = { from, heading: from.closest('section')?.querySelector('h3'), next }
    }
    setBusy(true)
    try {
      setSaved(await sent)
    } catch (err) {
      void load()
      return errorOf(err)
    } finally {
      setBusy(false)
    }
  }

  return { saved, error, load, busy, change }
}
