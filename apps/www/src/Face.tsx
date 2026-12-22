import { useEffect, useMemo, useRef, type CSSProperties } from 'react'
import { followPointer } from '../../web/src/character/pointer'
import type { Emotion } from '../../web/src/character/contract'
import {
  silhouetteLookOf,
  silhouetteSpecForSeed,
  silhouetteStill,
  silhouetteStyle,
  silhouetteSvgMarkup,
} from '../../web/src/character/silhouette'
import { CAST, type AgentId } from './cast'
import { useInView, useReducedMotion } from './hooks'

function specOf(agent: AgentId) {
  return { ...silhouetteSpecForSeed(agent), shape: CAST[agent].shape }
}

function bodyColor(agent: AgentId): CSSProperties {
  return { [`--polvo-char-sil-${specOf(agent).color}`]: CAST[agent].color } as CSSProperties
}

/** An agent's face as a still drawing. Decorative: the name is always written next to it. */
export function Face({ agent, size, emotion = null }: { agent: AgentId; size: number; emotion?: Emotion | null }) {
  const markup = useMemo(() => {
    const spec = specOf(agent)
    return silhouetteSvgMarkup(spec, size, silhouetteStill(spec, size, { emotion }))
  }, [agent, size, emotion])
  return (
    <span
      className="face"
      aria-hidden="true"
      style={{ width: size, height: size, ...bodyColor(agent) }}
      dangerouslySetInnerHTML={{ __html: markup }}
    />
  )
}

/**
 * The living character: it blinks, bobs and looks at the pointer while it is on screen. Off
 * screen, when the visitor asked for less motion, or before the page's script runs, it is the
 * still drawing.
 */
export function LiveFace({ agent, size, emotion = null }: { agent: AgentId; size: number; emotion?: Emotion | null }) {
  const box = useRef<HTMLSpanElement>(null)
  const reduced = useReducedMotion()
  const seen = useInView(box, { margin: '80px' })
  const live = seen && !reduced
  const still = useMemo(() => {
    const spec = specOf(agent)
    return silhouetteSvgMarkup(spec, size, silhouetteStill(spec, size, { emotion }))
  }, [agent, size, emotion])
  useEffect(() => {
    const el = box.current
    if (!el || !live) return
    el.replaceChildren()
    const handle = silhouetteStyle.mount(el, silhouetteLookOf(specOf(agent)))
    if (emotion) handle.express(emotion, 1)
    const pointer = followPointer(el, (point) => handle.attend?.(point))
    return () => {
      pointer.dispose()
      handle.dispose()
      el.innerHTML = still
    }
  }, [agent, emotion, live, still])
  return <span ref={box} className="face" aria-hidden="true" style={{ width: size, height: size, ...bodyColor(agent) }} dangerouslySetInnerHTML={{ __html: still }} />
}
