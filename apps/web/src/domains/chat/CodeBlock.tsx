import { useRef, useState, type ReactNode } from 'react'
import { CheckIcon, CopyIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'

/** Code keeps its lines and scrolls sideways; the button beside it copies all of it. */
export function CodeBlock({ children }: { children?: ReactNode }) {
  const code = useRef<HTMLPreElement>(null)
  const [copied, setCopied] = useState(false)

  async function copy() {
    try {
      await navigator.clipboard.writeText(code.current!.textContent.trimEnd())
      setCopied(true)
      setTimeout(() => setCopied(false), 1500)
    } catch {
      // Browsers only let a page write to the clipboard over HTTPS: select the code for a copy by hand.
      window.getSelection()?.selectAllChildren(code.current!)
    }
  }

  return (
    <div className="pv-code-block">
      <pre ref={code}>{children}</pre>
      <Button
        variant="tool"
        title={copied ? 'Copied' : 'Copy code'}
        aria-label={copied ? 'Copied' : 'Copy code'}
        onClick={() => void copy()}
      >
        {copied ? <CheckIcon /> : <CopyIcon />}
      </Button>
    </div>
  )
}
