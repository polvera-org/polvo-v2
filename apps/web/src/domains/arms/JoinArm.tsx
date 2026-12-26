import { useEffect, useRef, useState } from 'react'
import type { ArmCodeResponse } from '../../api'
import { Button } from '../../ui/Button'
import { joinCommand, onlyOnThisComputer } from './arms'
import { ShownCommand } from './ShownCommand'

/** A code that was just made, in the command that uses it. */
export function JoinArm({ code, renew, done }: { code: ArmCodeResponse; renew: () => void; done: () => void }) {
  const heading = useRef<HTMLHeadingElement>(null)
  const section = useRef<HTMLElement>(null)
  // Set when the code has expired. The command then goes, and with it the focus if it was there.
  const [expired, setExpired] = useState<{ tookFocus: boolean }>()
  const local = onlyOnThisComputer(window.location.hostname)
  // `polvo arm` sends a code over http only to its own computer.
  const refused = window.location.protocol === 'http:' && !local

  useEffect(() => {
    heading.current?.focus()
    heading.current?.scrollIntoView({ block: 'nearest' })
    setExpired(undefined)
    const expire = () => {
      const command = section.current?.querySelector('.arm-command')
      setExpired({ tookFocus: !!command?.contains(document.activeElement) })
    }
    const timer = setTimeout(expire, Date.parse(code.expires_at) - Date.now())
    return () => clearTimeout(timer)
  }, [code])

  const until = new Date(code.expires_at).toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' })
  return (
    <section ref={section} className="stack pref-group arm-join">
      <h3 ref={heading} tabIndex={-1}>
        Join a computer
      </h3>
      {refused ? (
        <p className="pref-warning">
          <span>
            A computer cannot join over http://. Start Polvo with a public HTTPS address (<code>--public-url</code>),
            open it there and make the code.
          </span>
        </p>
      ) : expired ? (
        <p role="status">This code has expired. Make a new one.</p>
      ) : (
        <>
          <p>Install Polvo on the other computer, then run this in its terminal:</p>
          <ShownCommand command={joinCommand(window.location.origin, code.code)} copyLabel="Copy join command" />
          <p>
            The code works for one computer, for ten minutes (until {until}). It is shown only this time: if you leave
            this page, make a new one.
          </p>
          {local && (
            <p className="pref-warning">
              <span>
                This command only works on the computer that runs Polvo. To join another computer, start Polvo with a
                public HTTPS address (<code>--public-url</code>), open it there and make the code.
              </span>
            </p>
          )}
          <p>The command says “Joined” when it has worked.</p>
        </>
      )}
      <footer className="pref-actions">
        {expired && !refused && (
          <Button variant="primary" autoFocus={expired.tookFocus} onClick={renew}>
            Make a new code
          </Button>
        )}
        <Button variant="quiet" onClick={done}>
          {expired || refused ? 'Close' : 'Done'}
        </Button>
      </footer>
    </section>
  )
}
