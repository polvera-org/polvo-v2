import { MoonIcon, SunIcon } from '@phosphor-icons/react'
import { useEffect, useState } from 'react'
import { Face } from '../Face'
import { useI18n } from '../i18n'
import { LOCALES, LOCALE_NAMES } from '../locale'
import { useTheme } from '../theme'

export function Logo() {
  return (
    <>
      <Face agent="polvo" size={28} />
      <span className="logo__word">polvo</span>
    </>
  )
}

export function LanguageSwitch() {
  const { locale, setLocale, t } = useI18n()
  return (
    <div className="lang" role="group" aria-label={t.nav.language}>
      {LOCALES.map((code) => (
        <button key={code} type="button" lang={code} aria-pressed={locale === code} title={LOCALE_NAMES[code].name} onClick={() => setLocale(code)}>
          <span aria-hidden="true">{LOCALE_NAMES[code].short}</span>
          <span className="sr-only">{LOCALE_NAMES[code].name}</span>
        </button>
      ))}
    </div>
  )
}

export function ThemeToggle() {
  const { t } = useI18n()
  const [theme, toggle] = useTheme()
  const label = theme === 'dark' ? t.nav.themeToLight : t.nav.themeToDark
  return (
    <button type="button" className="icon-button" aria-label={label} title={label} onClick={toggle}>
      {theme === 'dark' ? <SunIcon aria-hidden="true" /> : <MoonIcon aria-hidden="true" />}
    </button>
  )
}

/** The top bar. `onJoin` is the landing's own way to its form; without it the button links to /waitlist. */
export function Nav({ onJoin, home = false }: { onJoin?: () => void; home?: boolean }) {
  const { t } = useI18n()
  const [scrolled, setScrolled] = useState(false)
  useEffect(() => {
    const update = () => setScrolled(window.scrollY > 8)
    update()
    window.addEventListener('scroll', update, { passive: true })
    return () => window.removeEventListener('scroll', update)
  }, [])
  return (
    <header className="nav" data-scrolled={scrolled || undefined}>
      <a className="skip" href="#main">
        {t.nav.skip}
      </a>
      <div className="nav__inner">
        <a className="logo" href="/" aria-label={t.nav.home}>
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
              onClick={(event) => {
                event.preventDefault()
                onJoin()
              }}
            >
              {t.nav.join}
            </a>
          )}
        </div>
      </div>
    </header>
  )
}
