import { ArrowLeftIcon } from '@phosphor-icons/react'
import type { Content } from '../content/en'
import { LiveFace } from '../Face'
import { I18nProvider, useI18n } from '../i18n'
import type { SaveStep } from '../waitlist/client'
import { Waitlist } from '../waitlist/Waitlist'
import { WaitlistProvider } from '../waitlist/useWaitlist'
import { Nav } from './Nav'
import { Footer } from './sections'

const title = (t: Content) => t.meta.waitlistTitle

/** /waitlist: the same form on a page of its own, for links that point there. */
export function WaitlistPage({ save }: { save: SaveStep }) {
  return (
    <I18nProvider title={title}>
      <WaitlistProvider save={save}>
        <Nav />
        <Page />
        <Footer />
      </WaitlistProvider>
    </I18nProvider>
  )
}

function Page() {
  const { t } = useI18n()
  return (
    <main id="main" className="wl-page">
      <LiveFace agent="polvo" size={96} emotion="hello" />
      <h1>{t.waitlist.pageTitle}</h1>
      <p className="lede">{t.waitlist.pageLede}</p>
      <div className="final__form">
        <Waitlist placement="waitlist_page" autoFocus />
      </div>
      <a className="text-button wl-page__back" href="/">
        <ArrowLeftIcon aria-hidden="true" />
        {t.waitlist.back}
      </a>
    </main>
  )
}
