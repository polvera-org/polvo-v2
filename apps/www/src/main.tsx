/* The landing and the waitlist page are this one app; the address picks the page and the
   language (locale.ts). The build has already written the page as HTML (prerender.tsx), so this
   brings it to life in place. Every page sends one anonymous visit count (visit.ts). Fonts are
   served by this site: nothing comes from another server except the forms server the waitlist
   saves to. */
import './styles/index.css'

import { createRoot, hydrateRoot } from 'react-dom/client'
import { loadContent } from './content/load'
import { localeOfPath, pageOfPath } from './locale'
import { Site } from './page/Site'
import { sendVisit } from './visit'
import { createClient } from './waitlist/client'

const root = document.getElementById('root')
if (!root) throw new Error('the page has no #root')

const page = pageOfPath(window.location.pathname)
const locale = localeOfPath(window.location.pathname)

void loadContent(locale).then((content) => {
  const site = <Site page={page} locale={locale} content={content} save={createClient()} />
  /* the dev server sends an empty page; the build sends the whole page */
  if (root.firstElementChild) hydrateRoot(root, site)
  else createRoot(root).render(site)
})

sendVisit()
