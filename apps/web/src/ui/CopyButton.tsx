import { useState } from 'react'
import { CheckIcon, CopyIcon } from '@phosphor-icons/react'
import { Button } from './Button'

/** Copies what `text` gives. `source` is the element that shows it. */
export function CopyButton({ label, text, source }: { label: string; text: () => string; source: () => Node }) {
  const [copied, setCopied] = useState(false)

  async function copy() {
    try {
      await navigator.clipboard.writeText(text())
      setCopied(true)
      setTimeout(() => setCopied(false), 1500)
    } catch {
      // Browsers only let a page write to the clipboard over HTTPS: select the text for a copy by hand.
      window.getSelection()?.selectAllChildren(source())
    }
  }

  return (
    <Button
      variant="tool"
      title={copied ? 'Copied' : label}
      aria-label={copied ? 'Copied' : label}
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => void copy()}
    >
      {copied ? <CheckIcon /> : <CopyIcon />}
    </Button>
  )
}
