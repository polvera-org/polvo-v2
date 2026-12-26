import { useRef } from 'react'
import { CopyButton } from '../../ui/CopyButton'

/** A command for a terminal, with the button that copies it. */
export function ShownCommand({ command }: { command: string }) {
  const source = useRef<HTMLElement>(null)
  return (
    <div className="arm-command">
      <code ref={source}>{command}</code>
      <CopyButton label="Copy command" text={() => command} source={() => source.current!} />
    </div>
  )
}
