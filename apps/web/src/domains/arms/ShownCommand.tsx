import { useRef } from 'react'
import { CopyButton } from '../../ui/CopyButton'

/** A command for a terminal, with the button that copies it. `copyLabel` names what it copies. */
export function ShownCommand({ command, copyLabel }: { command: string; copyLabel: string }) {
  const source = useRef<HTMLElement>(null)
  return (
    <div className="arm-command">
      <code ref={source}>{command}</code>
      <CopyButton label={copyLabel} text={() => command} source={() => source.current!} />
    </div>
  )
}
