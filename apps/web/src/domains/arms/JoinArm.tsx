import { useEffect, useRef, useState } from 'react'
import type { ArmCodeResponse } from '../../api'
import { Button } from '../../ui/Button'
import { CopyButton } from '../../ui/CopyButton'
import { joinCommand, onlyOnThisComputer } from './arms'

/** A code that was just made, in the command that uses it. */
export function JoinArm({ code, renew, done }: { code: ArmCodeResponse; renew: () => void; done: () => void }) {
  const command = joinCommand(window.location.origin, code.code)
  const source = useRef<HTMLElement>(null)
  const heading = useRef<HTMLHeadingElement>(null)
  const [expired, setExpired] = useState(false)

  useEffect(() => {
    heading.current?.focus()
    heading.current?.scrollIntoView({ block: 'nearest' })
    setExpired(false)
    const timer = setTimeout(() => setExpired(true), Date.parse(code.expires_at) - Date.now())
    return () => clearTimeout(timer)
  }, [code])

  const until = new Date(code.expires_at).toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' })
  return (
    <section className="stack pref-group arm-join">
      <h3 ref={heading} tabIndex={-1}>
        Join a computer
      </h3>
      {expired ? (
        <p role="status">This code has expired. Make a new one.</p>
      ) : (
        <>
          <p>Install Polvo on the other computer, then run this in its terminal:</p>
          <div className="arm-command">
            <code ref={source}>{command}</code>
            <CopyButton label="Copy command" text={() => command} source={() => source.current!} />
          </div>
          <p>
            The code works for one computer, for ten minutes (until {until}). It is shown only this time: if you leave
            this page, make a new one.
          </p>
          {onlyOnThisComputer(window.location.hostname) && (
            <p className="pref-warning">
              This address only works on the computer that runs Polvo. To join another computer, open Polvo at an address
              that it can reach, and make the code there.
            </p>
          )}
          <p>The command says “Joined” when it has worked.</p>
        </>
      )}
      <footer className="pref-actions">
        {expired && (
          <Button variant="primary" onClick={renew}>
            Make a new code
          </Button>
        )}
        <Button variant="quiet" onClick={done}>
          {expired ? 'Close' : 'Done'}
        </Button>
      </footer>
    </section>
  )
}
