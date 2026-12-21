import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react'
import type { Content } from './content/en'
import { CONTENT, initialLocale, rememberLocale, type Locale } from './locale'

interface I18n {
  locale: Locale
  t: Content
  setLocale: (locale: Locale) => void
}

const Context = createContext<I18n | null>(null)

/** The page's language. `title` picks which of the page titles the browser tab shows. */
export function I18nProvider({ title, children }: { title: (t: Content) => string; children: ReactNode }) {
  const [locale, setLocaleState] = useState<Locale>(initialLocale)
  const t = CONTENT[locale]
  useEffect(() => {
    document.documentElement.lang = locale
    document.title = title(t)
  }, [locale, t, title])
  const setLocale = useCallback((next: Locale) => {
    rememberLocale(next)
    setLocaleState(next)
  }, [])
  const value = useMemo(() => ({ locale, t, setLocale }), [locale, t, setLocale])
  return <Context.Provider value={value}>{children}</Context.Provider>
}

export function useI18n(): I18n {
  const value = useContext(Context)
  if (!value) throw new Error('useI18n needs an I18nProvider above it')
  return value
}
