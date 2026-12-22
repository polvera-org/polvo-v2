import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react'
import type { Content } from './content/en'
import { loadContent } from './content/load'
import { LOCALE_PARAM, addressIn, pathOf, type Locale, type Page } from './locale'

interface I18n {
  locale: Locale
  t: Content
  page: Page
  /** Changes the language in place, so a half-filled form keeps its answers, and the address with it. */
  setLocale: (locale: Locale) => void
  /** The address of a page in the language being read. */
  href: (page: Page) => string
}

const Context = createContext<I18n | null>(null)

export const titleOf = (page: Page, t: Content) => (page === 'waitlist' ? t.meta.waitlistTitle : t.meta.title)

export function I18nProvider(p: { page: Page; locale: Locale; content: Content; children: ReactNode }) {
  const { page } = p
  const [{ locale, t }, setWords] = useState({ locale: p.locale, t: p.content })
  /* English was asked for in the address (a Portuguese browser that chose it): links keep asking */
  const [asked, setAsked] = useState(false)
  useEffect(() => setAsked(new URLSearchParams(window.location.search).has(LOCALE_PARAM)), [])
  useEffect(() => {
    document.documentElement.lang = locale
    document.title = titleOf(page, t)
  }, [locale, t, page])
  const setLocale = useCallback(
    (next: Locale) => {
      void loadContent(next).then((content) => {
        window.history.replaceState(null, '', addressIn(next, page, window.location.search, window.location.hash))
        setAsked(next === 'en-US')
        setWords({ locale: next, t: content })
      })
    },
    [page],
  )
  const href = useCallback((to: Page) => (locale === 'en-US' && asked ? addressIn(locale, to, '') : pathOf(to, locale)), [locale, asked])
  const value = useMemo(() => ({ locale, t, page, setLocale, href }), [locale, t, page, setLocale, href])
  return <Context.Provider value={value}>{p.children}</Context.Provider>
}

export function useI18n(): I18n {
  const value = useContext(Context)
  if (!value) throw new Error('useI18n needs an I18nProvider above it')
  return value
}
