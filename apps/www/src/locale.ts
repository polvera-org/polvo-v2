/*
 * Which language the page speaks. In order: `?lang=` in the address (so a link can be shared in
 * one language), the choice the visitor made with the switch (kept in this browser), then the
 * browser's own languages: any Portuguese is pt-BR, everything else en-US.
 */
import { en, type Content } from './content/en'
import { pt } from './content/pt'

export const LOCALES = ['en-US', 'pt-BR'] as const
export type Locale = (typeof LOCALES)[number]

export const CONTENT: Record<Locale, Content> = { 'en-US': en, 'pt-BR': pt }
export const LOCALE_NAMES: Record<Locale, { short: string; name: string }> = {
  'en-US': { short: 'EN', name: 'English' },
  'pt-BR': { short: 'PT', name: 'Português' },
}

export const LOCALE_PARAM = 'lang'
export const LOCALE_KEY = 'polvo-www-lang'

/** A tag such as "pt", "pt-PT" or "EN_us" as one of the page's languages, or null. */
export function localeOf(tag: string | null | undefined): Locale | null {
  const lower = (tag ?? '').trim().toLowerCase()
  if (/^pt([-_]|$)/.test(lower)) return 'pt-BR'
  if (/^en([-_]|$)/.test(lower)) return 'en-US'
  return null
}

export function detectLocale(search: string, saved: string | null, languages: readonly string[]): Locale {
  const asked = localeOf(new URLSearchParams(search).get(LOCALE_PARAM))
  if (asked) return asked
  const kept = LOCALES.find((locale) => locale === saved)
  if (kept) return kept
  /* the first language the page speaks wins, so "fr, pt, en" is pt-BR and "de, en, pt" is en-US */
  for (const tag of languages) {
    const locale = localeOf(tag)
    if (locale) return locale
  }
  return 'en-US'
}

function saved(): string | null {
  try {
    return localStorage.getItem(LOCALE_KEY)
  } catch {
    return null
  }
}

export function initialLocale(): Locale {
  return detectLocale(window.location.search, saved(), navigator.languages ?? [navigator.language])
}

/** Keep an explicit choice, and put it in the address so the page can be shared as it is read. */
export function rememberLocale(locale: Locale): void {
  try {
    localStorage.setItem(LOCALE_KEY, locale)
  } catch {
    // private mode: the choice lasts for this page only
  }
  const url = new URL(window.location.href)
  url.searchParams.set(LOCALE_PARAM, locale)
  window.history.replaceState(null, '', url)
}
