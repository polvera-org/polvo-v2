import { LiveFace } from '../Face'
import { useI18n } from '../i18n'
import { Icon } from '../Icon'
import { Waitlist } from '../waitlist/Waitlist'
import { Nav } from './Nav'
import { Footer, Requirements } from './sections'

/** /waitlist: the same form on a page of its own, for links that point there. */
export function WaitlistPage() {
  const { t, href } = useI18n()
  return (
    <>
      <Nav />
      <main id="main" className="wl-page">
        <LiveFace agent="polvo" size={96} emotion="hello" />
        <h1>{t.waitlist.pageTitle}</h1>
        <p className="lede">{t.waitlist.pageLede}</p>
        <div className="final__form">
          <Waitlist placement="waitlist_page" inline autoFocus />
          <Requirements />
        </div>
        <a className="text-button wl-page__back" href={href('home')}>
          <Icon name="arrowLeft" />
          {t.waitlist.back}
        </a>
      </main>
      <Footer />
    </>
  )
}
