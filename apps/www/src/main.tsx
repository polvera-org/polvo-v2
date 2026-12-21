/* The landing (index.html) and the waitlist (waitlist.html) are this one app; the path picks the
   page. Every page sends one anonymous visit count (visit.ts). Fonts are served by this site:
   nothing comes from another server except the forms server the waitlist saves to. */
import './styles/index.css'

import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './page/App'
import { WaitlistPage } from './page/WaitlistPage'
import { sendVisit } from './visit'
import { isWaitlistPath } from './waitlist/capture'
import { createClient } from './waitlist/client'

const root = document.getElementById('root')
if (!root) throw new Error('index.html or waitlist.html has no #root')

const save = createClient()
createRoot(root).render(
  <StrictMode>{isWaitlistPath(window.location.pathname) ? <WaitlistPage save={save} /> : <App save={save} />}</StrictMode>,
)

sendVisit()
