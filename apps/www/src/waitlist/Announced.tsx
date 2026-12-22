import { useEffect, useRef, type ReactNode } from 'react'

/** A heading that takes the focus when it appears, so a screen reader hears what just happened. */
export function Announced({ children, className }: { children: ReactNode; className: string }) {
  const heading = useRef<HTMLHeadingElement>(null)
  useEffect(() => heading.current?.focus({ preventScroll: true }), [])
  return (
    <h3 ref={heading} tabIndex={-1} className={className}>
      {children}
    </h3>
  )
}
