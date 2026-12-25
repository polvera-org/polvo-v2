import { useCallback, useEffect, useRef, useState, type RefObject } from 'react'

/** Whether the reader is at the end of the chat. "At" allows a few pixels, so that nobody is left behind by one. */
const isAtEnd = (box: HTMLElement) => box.scrollHeight - box.scrollTop - box.clientHeight < 24

/**
 * The one rule for moving a chat: it goes to its end only for a reader who is at the end. Once they
 * have scrolled up, nothing that arrives, opens or grows moves them, until they come back.
 */
export function useFollowEnd(scroll: RefObject<HTMLDivElement | null>) {
  const atEnd = useRef(true)
  const [away, setAway] = useState(false)
  /** Where the chat was last seen, to tell a scroll up from content that grew below. */
  const top = useRef(0)
  const set = useCallback((value: boolean) => {
    atEnd.current = value
    setAway(!value)
  }, [])
  const toEnd = useCallback(() => {
    const box = scroll.current
    if (!box) return
    box.scrollTop = box.scrollHeight
    top.current = box.scrollTop
  }, [scroll])
  /** Looks where the reader is now. */
  const look = useCallback(() => {
    if (scroll.current) set(isAtEnd(scroll.current))
  }, [scroll, set])

  /** Follows from now on, for a message that is on its way. The answer puts the reader back if it was not sent. */
  const expect = useCallback(() => {
    const was = atEnd.current
    const at = scroll.current?.scrollTop ?? 0
    set(true)
    return () => {
      // A reader who scrolled meanwhile is where they want to be.
      if (!was && atEnd.current && scroll.current) scroll.current.scrollTop = at
      look()
    }
  }, [scroll, set, look])

  useEffect(() => {
    const box = scroll.current
    if (!box) return
    let size = ''
    const measure = () => {
      const { width, height } = box.getBoundingClientRect()
      return `${width} ${height}`
    }
    const onScroll = () => {
      // While the pane slides, the next size is here before `resized` has put the chat back at
      // the end. That is not the reader leaving it.
      if (measure() !== size) return
      // Only a scroll up leaves the end. More can be written between a scroll and its event, and
      // on the way down to the end the reader is not there yet.
      const up = box.scrollTop < top.current
      top.current = box.scrollTop
      const below = box.scrollHeight - box.scrollTop - box.clientHeight
      if (isAtEnd(box) && (!up || below < 1)) set(true)
      else if (up) set(false)
    }
    // What the chat holds grows with a reply, a result, a picture or a code block, and the chat
    // itself changes size with the keyboard, the queue or a sidebar.
    const resized = new ResizeObserver(() => {
      size = measure()
      if (atEnd.current) toEnd()
      // What was closed, or a larger window, can bring the end to a reader. A hidden pane says nothing.
      else if (box.clientHeight && isAtEnd(box)) set(true)
    })
    const watch = () => {
      for (const part of box.children) resized.observe(part, { box: 'border-box' })
    }
    const parts = new MutationObserver(watch)
    // What the reader opens stays where they pressed, also at the end.
    const onClick = (event: Event) => {
      if ((event.target as Element).closest('[aria-expanded], summary')) set(false)
    }
    box.addEventListener('scroll', onScroll)
    box.addEventListener('click', onClick, true)
    resized.observe(box)
    parts.observe(box, { childList: true })
    watch()
    return () => {
      box.removeEventListener('scroll', onScroll)
      box.removeEventListener('click', onClick, true)
      resized.disconnect()
      parts.disconnect()
    }
  }, [scroll, set, toEnd])

  return { atEnd, away, set, toEnd, look, expect }
}
