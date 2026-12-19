import { useLayoutEffect, useRef } from 'react'
import { followPointer } from '../character/pointer'
import {
  silhouetteStyle,
  silhouetteLookOf,
  silhouetteSpecForSeed,
  silhouetteSvgMarkup,
  type SilhouetteShapeId,
} from '../character/silhouette'
import type { Agent } from './model'

const defaults: Record<string, SilhouetteShapeId> = {
  polvo: 'octopus',
  ada: 'crab',
  nova: 'brain',
  milo: 'cloud',
}
export function shapeOf(agent: Agent) {
  return agent.shape ?? defaults[agent.id] ?? silhouetteSpecForSeed(agent.id).shape
}
export function Avatar({
  agent,
  size,
  framed = false,
}: {
  agent: Agent
  size: number
  framed?: boolean
}) {
  const box = useRef<HTMLSpanElement>(null)
  const shape = shapeOf(agent)
  const px = framed ? Math.round(size * 0.79) : size
  useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const spec = { ...silhouetteSpecForSeed(agent.id), shape }
    el.style.setProperty(`--polvo-char-sil-${spec.color}`, agent.color)
    if (size < 32) {
      el.innerHTML = silhouetteSvgMarkup(spec, px)
      return () => el.replaceChildren()
    }
    const handle = silhouetteStyle.mount(el, silhouetteLookOf(spec))
    const pointer = px >= 48 ? followPointer(el, (point) => handle.attend?.(point)) : null
    return () => {
      pointer?.dispose()
      handle.dispose()
    }
  }, [agent.id, agent.color, agent.avatar, shape, px, size])
  if (agent.avatar)
    return (
      <img
        className="agent-avatar"
        alt=""
        draggable={false}
        src={agent.avatar}
        width={size}
        height={size}
        style={{ borderRadius: '50%', objectFit: 'cover', flex: 'none' }}
      />
    )
  return (
    <span
      aria-hidden="true"
      className="agent-avatar"
      style={{
        display: 'grid',
        placeItems: 'center',
        width: size,
        height: size,
        flex: 'none',
        borderRadius: '50%',
        background: framed ? `color-mix(in srgb, ${agent.color} 20%, var(--surface))` : undefined,
      }}
    >
      <span ref={box} style={{ display: 'flex', width: px, height: px }} />
    </span>
  )
}
