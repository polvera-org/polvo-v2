import type { Content } from '../content/en'
import { I18nProvider } from '../i18n'
import type { Locale, Page } from '../locale'
import type { SaveStep } from '../waitlist/client'
import { WaitlistProvider } from '../waitlist/useWaitlist'
import { Landing } from './Landing'
import { WaitlistPage } from './WaitlistPage'

/** One page of the site in one language. The build renders it to HTML and the browser hydrates it. */
export function Site(p: { page: Page; locale: Locale; content: Content; save: SaveStep }) {
  return (
    <I18nProvider page={p.page} locale={p.locale} content={p.content}>
      <WaitlistProvider save={p.save}>{p.page === 'waitlist' ? <WaitlistPage /> : <Landing />}</WaitlistProvider>
    </I18nProvider>
  )
}
