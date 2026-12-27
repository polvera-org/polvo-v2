import { useEffect, useMemo, useRef, useState } from 'react'
import { Button } from '../ui/Button'
import { OpenAddress } from './OpenAddress'
import { runningPage, stillPage } from './pageText'
import { webAddress } from './webAddress'
import './pageFrame.css'

/**
 * A page that Polvo did not write, such as one of an agent. The sandbox gives it an origin of its own, so it has
 * no cookie, no storage and no way to the app around it: never add `allow-same-origin`. Its scripts are off until
 * the owner runs them. `frame-src` in index.html keeps it from moving itself to another address.
 */
export function PageFrame({ title, html }: { title: string; html: string }) {
  const frame = useRef<HTMLIFrameElement>(null)
  // The text that the owner chose to run. A page that has changed since then is another page.
  const [trusted, setTrusted] = useState<string | null>(null)
  const running = trusted === html
  const text = useMemo(() => (running ? runningPage(html) : stillPage(html)), [running, html])
  const [asked, setAsked] = useState<string | null>(null)
  const answeredAt = useRef(-Infinity)

  // A running page says which link was clicked, and it can lie. So its word opens nothing, it counts only just
  // after a real click or key, and a page that keeps asking leaves time to stop it.
  useEffect(() => {
    if (!running) return
    const told = (event: MessageEvent) => {
      if (event.source !== frame.current?.contentWindow || typeof event.data !== 'string') return
      // A click or a key counts only if it was in the page.
      if (document.activeElement !== frame.current) return
      if (!navigator.userActivation?.isActive || performance.now() - answeredAt.current < 1000) return
      const address = webAddress(event.data)
      if (address) setAsked((now) => now ?? address)
    }
    addEventListener('message', told)
    return () => {
      removeEventListener('message', told)
      setAsked(null)
    }
  }, [running])

  // A frame keeps what is dragged over it to itself, and the pane under it could not take a drop.
  useEffect(() => {
    const drag = (event: Event) => {
      if (frame.current) frame.current.style.pointerEvents = event.type === 'dragstart' ? 'none' : ''
    }
    const events = ['dragstart', 'dragend', 'drop']
    for (const name of events) addEventListener(name, drag, true)
    return () => {
      for (const name of events) removeEventListener(name, drag, true)
    }
  }, [])

  // A click in the page does not reach the pane, which has to know that it is the one in use.
  useEffect(() => {
    const entered = () => {
      if (document.activeElement === frame.current)
        frame.current?.dispatchEvent(new FocusEvent('focusin', { bubbles: true }))
    }
    addEventListener('blur', entered)
    return () => removeEventListener('blur', entered)
  }, [])

  return (
    <>
      <div className="page-bar">
        <span role="status">
          {running
            ? "This page's scripts are running. They can take what you type, here or elsewhere in Polvo, and send it out."
            : 'An agent made this page. Its scripts are off.'}
        </span>
        <Button variant="quiet" onClick={() => setTrusted(running ? null : html)}>
          {running ? 'Stop' : "Run this page's scripts"}
        </Button>
      </div>
      <iframe
        key={String(running)}
        ref={frame}
        className="page-frame"
        title={title}
        // Without scripts, the only new tab is one of Polvo's that asks where to go. It has to be free of the sandbox.
        sandbox={running ? 'allow-scripts' : 'allow-popups allow-popups-to-escape-sandbox'}
        srcDoc={text}
      />
      {asked && (
        <OpenAddress
          address={asked}
          note="The page wrote this address. It can hold what you typed in the page."
          close={() => {
            answeredAt.current = performance.now()
            setAsked(null)
          }}
        />
      )}
    </>
  )
}
