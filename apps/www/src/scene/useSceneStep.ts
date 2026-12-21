import { useEffect, useState } from 'react'

/*
 * The scene's script. Every scenario plays the same beats: the request is typed and sent, the
 * main agent looks something up and makes a plan, three teammates start one after the other and
 * work at the same time, each finishes with a file, and the main agent sums up.
 */
export const BEAT = {
  empty: 0,
  typing: 1,
  sent: 2,
  lookup: 3,
  plan: 4,
  /** Task i starts at firstStart + i and ends at firstEnd + i. */
  firstStart: 5,
  firstEnd: 8,
  summary: 11,
} as const

export const LAST_BEAT = BEAT.summary

/** How long each beat lasts before the next, in milliseconds. */
const HOLD = [500, 1900, 550, 1000, 1000, 380, 380, 1700, 750, 750, 900]
export const TYPING_MS = HOLD[BEAT.typing] - 300

/** The beat the scene is on. It moves only while `playing`; `still` shows the end at once. */
export function useSceneStep(playing: boolean, still: boolean): number {
  const [step, setStep] = useState(still ? LAST_BEAT : 0)
  useEffect(() => {
    if (still) return setStep(LAST_BEAT)
    if (!playing || step >= LAST_BEAT) return
    const timer = window.setTimeout(() => setStep(step + 1), HOLD[step])
    return () => window.clearTimeout(timer)
  }, [playing, still, step])
  return step
}

/** The request, typed out over the typing beat. */
export function useTyped(text: string, typing: boolean): string {
  const [count, setCount] = useState(0)
  useEffect(() => {
    if (!typing) return
    const start = performance.now()
    let frame = requestAnimationFrame(function tick(now) {
      const next = Math.min(text.length, Math.ceil(((now - start) / TYPING_MS) * text.length))
      setCount(next)
      if (next < text.length) frame = requestAnimationFrame(tick)
    })
    return () => cancelAnimationFrame(frame)
  }, [text, typing])
  return typing ? text.slice(0, count) : ''
}
