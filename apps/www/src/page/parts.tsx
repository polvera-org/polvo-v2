import { useRef, type CSSProperties, type ReactNode } from 'react'
import { useInView } from '../hooks'

/**
 * Fades and rises once, the first time it comes on screen. `data-seen` also starts what is drawn
 * inside. Without scripts it is simply there (the styles hide it only under `html.js`).
 */
export function Reveal({ children, className = '', delay = 0 }: { children: ReactNode; className?: string; delay?: number }) {
  const ref = useRef<HTMLDivElement>(null)
  const seen = useInView(ref, { once: true, margin: '0px 0px -10% 0px' })
  return (
    <div ref={ref} className={`reveal ${className}`} data-seen={seen || undefined} style={{ '--delay': `${delay}ms` } as CSSProperties}>
      {children}
    </div>
  )
}

export function SectionHead({ eyebrow, title, lede, id }: { eyebrow: string; title: string; lede?: string; id: string }) {
  return (
    <Reveal className="head">
      <p className="eyebrow">{eyebrow}</p>
      <h2 id={id}>{title}</h2>
      {lede && <p className="lede">{lede}</p>}
    </Reveal>
  )
}
