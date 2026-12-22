import { useEffect, useState } from 'react'

/*
 * The scene's script. Every job plays the same beats: the request is typed and sent, the main
 * agent looks something up, proposes a plan and asks, the visitor's stand-in says go, the
 * teammates work and each finishes with a file, the main agent sums up, and one of the files
 * opens beside the chat.
 */
export const BEAT = {
  empty: 0,
  typing: 1,
  sent: 2,
  lookup: 3,
  plan: 4,
  go: 5,
  start: 6,
  /** Task i is done at firstDone + i. */
  firstDone: 7,
  summary: 10,
  result: 11,
} as const

export const LAST_BEAT = BEAT.result

/** How long each beat lasts before the next, in milliseconds. */
const HOLD = [400, 1500, 500, 900, 1900, 800, 1400, 700, 700, 700, 1500]
export const TYPING_MS = HOLD[BEAT.typing] - 300

/** The beat the scene is on, from `first`. It moves only while `playing`. */
export function useSceneStep(first: number, playing: boolean): number {
  const [step, setStep] = useState(first)
  useEffect(() => {
    if (!playing || step >= LAST_BEAT) return
    const timer = window.setTimeout(() => setStep(step + 1), HOLD[step])
    return () => window.clearTimeout(timer)
  }, [playing, step])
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
