import { useRef, type ReactNode } from 'react'
import { CopyButton } from '../../ui/CopyButton'

/** Code keeps its lines and scrolls sideways; the button beside it copies all of it. */
export function CodeBlock({ children }: { children?: ReactNode }) {
  const code = useRef<HTMLPreElement>(null)
  return (
    <div className="pv-code-block">
      <pre ref={code}>{children}</pre>
      <CopyButton label="Copy code" text={() => code.current!.textContent.trimEnd()} source={() => code.current!} />
    </div>
  )
}
