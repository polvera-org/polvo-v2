import { useEffect, useMemo, useRef, useState, type RefObject } from 'react'
import { Button } from '../ui/Button'
import { cleanPage } from './cleanPage'
import { OpenAddress } from './OpenAddress'
import { EMPTY_PAGE, runningPage } from './pageText'
import { webAddress } from './webAddress'
import './pageFrame.css'

/**
 * A page that Polvo did not write, such as one of an agent. Its scripts are off until the owner runs them, and then
 * it gets another frame: the two never share one, so each keeps its own `sandbox` for as long as it lives.
 * `frame-src` in index.html keeps both from moving themselves to another address.
 */
export function PageFrame({ title, html }: { title: string; html: string }) {
  const frame = useRef<HTMLIFrameElement>(null)
  // The text that the owner chose to run. A page that has changed since then is another page, also when it changes back.
  const [trusted, setTrusted] = useState<string | null>(null)
  const running = trusted === html
  if (trusted !== null && !running) setTrusted(null)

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
    // Firefox tells it before the frame has the focus.
    const entered = () =>
      setTimeout(() => {
        if (document.activeElement === frame.current)
          frame.current?.dispatchEvent(new FocusEvent('focusin', { bubbles: true }))
      })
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
      {running ? (
        <RunningFrame frame={frame} title={title} html={html} />
      ) : (
        <StillFrame key={html} frame={frame} title={title} html={html} />
      )}
    </>
  )
}

type FrameProps = { frame: RefObject<HTMLIFrameElement | null>; title: string; html: string }

/**
 * The page without its scripts. `allow-same-origin` lets Polvo move the cleaned elements in, and gives the page
 * nothing, because nothing in it can run: never add `allow-scripts`. The popups are Polvo's own tab that asks where
 * a link goes. It has to be free of the sandbox to run at all.
 */
function StillFrame({ frame, title, html }: FrameProps) {
  const fill = () => {
    const empty = frame.current?.contentDocument
    if (!empty) return
    const page = cleanPage(html)
    page.firstElementChild!.prepend(...empty.head.childNodes)
    empty.documentElement.replaceWith(page)
  }
  return (
    <iframe
      ref={frame}
      className="page-frame"
      title={title}
      sandbox="allow-same-origin allow-popups allow-popups-to-escape-sandbox"
      srcDoc={EMPTY_PAGE}
      onLoad={fill}
    />
  )
}

/**
 * The page with its scripts. It has an origin of its own, so no cookie, no storage and no way to the app around it:
 * never add `allow-same-origin`.
 */
function RunningFrame({ frame, title, html }: FrameProps) {
  const text = useMemo(() => runningPage(html), [html])
  const [asked, setAsked] = useState<string | null>(null)
  const answeredAt = useRef(-Infinity)

  // The page says which link was clicked, and it can lie. So its word opens nothing, it counts only just after a real
  // click or key, and a page that keeps asking leaves time to stop it.
  useEffect(() => {
    const told = (event: MessageEvent) => {
      if (event.source !== frame.current?.contentWindow || typeof event.data !== 'string') return
      // A click or a key counts only if it was in the page.
      if (document.activeElement !== frame.current) return
      if (!navigator.userActivation?.isActive || performance.now() - answeredAt.current < 1000) return
      const address = webAddress(event.data)
      if (address) setAsked((now) => now ?? address)
    }
    addEventListener('message', told)
    return () => removeEventListener('message', told)
  }, [frame])

  return (
    <>
      <iframe ref={frame} className="page-frame" title={title} sandbox="allow-scripts" srcDoc={text} />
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
