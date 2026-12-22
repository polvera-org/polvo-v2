import { useEffect, useState, type MouseEvent } from 'react'
import { Face } from '../Face'
import { useI18n } from '../i18n'
import { Icon } from '../Icon'
import { LOCALES, LOCALE_NAMES, addressIn } from '../locale'
import { toggleTheme } from '../theme'

export function Logo() {
  return (
    <>
      <Face agent="polvo" size={28} />
      <span className="logo__word">polvo</span>
    </>
  )
}

/** Each language is a link to the page in that language; a click changes it in place, so a form keeps its answers. */
export function LanguageSwitch() {
  const { locale, page, setLocale, t } = useI18n()
  return (
    <nav className="lang" aria-label={t.nav.language}>
      {LOCALES.map((code) => (
        <a
          key={code}
          href={addressIn(code, page, '')}
          lang={code}
          hrefLang={code}
          aria-current={locale === code ? 'true' : undefined}
          title={LOCALE_NAMES[code].name}
          onClick={(event: MouseEvent) => {
            if (event.metaKey || event.ctrlKey || event.shiftKey) return
            event.preventDefault()
            setLocale(code)
          }}
        >
          <span aria-hidden="true">{LOCALE_NAMES[code].short}</span>
          <span className="sr-only">{LOCALE_NAMES[code].name}</span>
        </a>
      ))}
    </nav>
  )
}

/** Both icons are in the page and the styles show the one for the theme in use, so it is right before any script runs. */
export function ThemeToggle() {
  const { t } = useI18n()
  return (
    <button type="button" className="icon-button theme-toggle" aria-label={t.nav.theme} title={t.nav.theme} onClick={toggleTheme}>
      <Icon name="moon" className="theme-toggle__moon" />
      <Icon name="sun" className="theme-toggle__sun" />
    </button>
  )
}

/** True once the hero's own form has scrolled away: a phone then gets a small Join button in the bar. */
function useHeroFormGone(): boolean {
  const [gone, setGone] = useState(false)
  useEffect(() => {
    const form = document.querySelector('.hero__form')
    if (!form) return
    const observer = new IntersectionObserver(([entry]) => setGone(!entry.isIntersecting && entry.boundingClientRect.top < 0))
    observer.observe(form)
    return () => observer.disconnect()
  }, [])
  return gone
}

/** The top bar. `onJoin` is the landing's own way to its form. */
export function Nav({ onJoin, home = false }: { onJoin?: () => void; home?: boolean }) {
  const { t, href } = useI18n()
  const [scrolled, setScrolled] = useState(false)
  const formGone = useHeroFormGone()
  useEffect(() => {
    const update = () => setScrolled(window.scrollY > 8)
    update()
    window.addEventListener('scroll', update, { passive: true })
    return () => window.removeEventListener('scroll', update)
  }, [])
  return (
    <header className="nav" data-scrolled={scrolled || undefined} data-join={formGone || undefined}>
      <a className="skip" href="#main">
        {t.nav.skip}
      </a>
      <div className="nav__inner">
        <a className="logo" href={href('home')} aria-label={t.nav.home}>
          <Logo />
        </a>
        {home && (
          <nav className="nav__links" aria-label="Polvo">
            {t.nav.links.map((link) => (
              <a key={link.href} href={link.href}>
                {link.label}
              </a>
            ))}
          </nav>
        )}
        <div className="nav__tools">
          <LanguageSwitch />
          <ThemeToggle />
          {onJoin && (
            <a
              className="button button--primary button--small nav__join"
              href="#join"
              aria-label={t.nav.join}
              onClick={(event) => {
                event.preventDefault()
                onJoin()
              }}
            >
              <span className="nav__join-long">{t.nav.join}</span>
              <span className="nav__join-short">{t.nav.joinShort}</span>
            </a>
          )}
        </div>
      </div>
    </header>
  )
}
