import { WarningCircleIcon } from '@phosphor-icons/react'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Button } from '../ui/Button'
import { useStored } from './model'
import './pageFrame.css'

/** The page runs what is written in it and loads nothing: no request, and no picture but one in the page itself. */
const policy = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:"

/**
 * Stands before the page, so it holds before any of the page runs. The base makes `#part` a place in the page,
 * not in the app. A link to anywhere else does nothing: followed, it would leave the browser's error here.
 */
const first = `<meta http-equiv="Content-Security-Policy" content="${policy}"><base href="about:srcdoc"><script>
addEventListener('click', (event) => {
  const link = event.target.closest?.('a[href]')
  if (link && !/^(about:srcdoc|javascript:)/.test(link.href)) event.preventDefault()
}, true)
</script>`

/**
 * A page that Polvo did not write, such as one of an agent. The sandbox gives it an origin of its own, so it has
 * no cookie, no storage and no way to the app around it. It may run scripts and nothing else: never add
 * `allow-same-origin`. `frame-src` in index.html keeps it from moving itself to another address.
 */
export function PageFrame({ path, title, html }: { path: string; title: string; html: string }) {
  const frame = useRef<HTMLIFrameElement>(null)
  // A script that never ends can freeze the app too, and the app opens its panes again after a reload.
  const [loading, setLoading] = useStored<string | null>('page-loading', null)
  const [stuck, setStuck] = useState(loading === path)

  useLayoutEffect(() => {
    if (stuck) return
    const loaded = () => setLoading((now) => (now === path ? null : now))
    const page = frame.current!
    setLoading(path)
    page.addEventListener('load', loaded)
    return () => {
      page.removeEventListener('load', loaded)
      loaded()
    }
  }, [path, html, stuck, setLoading])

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

  if (stuck)
    return (
      <div className="pv-content-empty">
        <WarningCircleIcon size={24} />
        <strong>This page did not finish loading last time</strong>
        <span>A script in it may never end. Raw shows its source.</span>
        <Button className="pv-suggestion" onClick={() => setStuck(false)}>
          Show the page anyway
        </Button>
      </div>
    )
  return <iframe ref={frame} className="page-frame" title={title} sandbox="allow-scripts" srcDoc={first + html} />
}
