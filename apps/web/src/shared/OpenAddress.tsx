import { useEffect, useState } from 'react'
import { Button } from '../ui/Button'
import { Sheet } from './Preferences'
import { webAddress } from './webAddress'
import './pageFrame.css'

/**
 * Asks before a link of a page is followed. The page wrote the address, so all of it is shown, as the browser
 * reads it, and only a click on "Open" follows it.
 */
export function OpenAddress({
  address,
  note,
  close,
  inThisTab,
}: {
  address: string
  note?: string
  close: () => void
  inThisTab?: boolean
}) {
  // The second click of a double click must not answer a question that the first one raised.
  const [ready, setReady] = useState(false)
  useEffect(() => {
    const wait = setTimeout(() => setReady(true), 500)
    return () => clearTimeout(wait)
  }, [])
  return (
    <Sheet title="Open this address?" close={close}>
      <div className="stack page-address">
        <strong>{new URL(address).host}</strong>
        {/* A long address scrolls, by keyboard too. */}
        <code tabIndex={0} aria-label="The full address">
          {address}
        </code>
        {note && <p>{note}</p>}
        <footer className="pref-actions">
          <Button variant="quiet" onClick={close}>
            Cancel
          </Button>
          {ready ? (
            <a
              className="primary"
              href={address}
              target={inThisTab ? undefined : '_blank'}
              rel="noopener noreferrer"
              onClick={inThisTab ? undefined : close}
            >
              Open
            </a>
          ) : (
            <Button variant="primary" disabled>
              Open
            </Button>
          )}
        </footer>
      </div>
    </Sheet>
  )
}

const LINK = '#link='

/** Where a link of a page without scripts goes instead: a tab of Polvo that asks first. The server never sees it. */
export const askFirst = (address: string) => `${location.origin}/${LINK}${encodeURIComponent(address)}`

/** The address that this tab was opened to ask about. */
export function addressToAsk(hash: string): string | null {
  if (!hash.startsWith(LINK)) return null
  try {
    return webAddress(decodeURIComponent(hash.slice(LINK.length)))
  } catch {
    return null
  }
}

/** All that such a tab shows. It needs no session. */
export function AskTab({ address }: { address: string }) {
  const [cancelled, setCancelled] = useState(false)
  const cancel = () => {
    setCancelled(true)
    window.close()
  }
  return (
    <main className="loading-screen">
      <img className="brand-mark" src="/polvo.svg" alt="" />
      {/* A browser may refuse to close the tab. */}
      {cancelled && <p>Nothing was opened. You can close this tab.</p>}
      {!cancelled && <OpenAddress address={address} close={cancel} inThisTab />}
    </main>
  )
}
