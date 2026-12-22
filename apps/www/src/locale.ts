/*
 * Which language a page speaks is in its address: `/` and `/waitlist` are en-US, `/pt` and
 * `/pt/waitlist` are pt-BR. Nothing is stored. A first visit to an English address from a
 * Portuguese browser moves to the Portuguese one before anything is drawn (addressFor), and
 * `?lang=` asks for a language outright: old links use it, and it is how a Portuguese browser
 * stays on the English page.
 */
export const LOCALES = ['en-US', 'pt-BR'] as const
export type Locale = (typeof LOCALES)[number]
export type Page = 'home' | 'waitlist'

export const LOCALE_NAMES: Record<Locale, { short: string; name: string }> = {
  'en-US': { short: 'EN', name: 'English' },
  'pt-BR': { short: 'PT', name: 'Português' },
}

export const LOCALE_PARAM = 'lang'

/** A tag such as "pt", "pt-PT" or "EN_us" as one of the page's languages, or null. */
export function localeOf(tag: string | null | undefined): Locale | null {
  const lower = (tag ?? '').trim().toLowerCase()
  if (/^pt([-_]|$)/.test(lower)) return 'pt-BR'
  if (/^en([-_]|$)/.test(lower)) return 'en-US'
  return null
}

const bare = (pathname: string) => pathname.replace(/\.html$/, '').replace(/\/+$/, '')

export function localeOfPath(pathname: string): Locale {
  return /^\/pt(\/|$)/.test(bare(pathname)) ? 'pt-BR' : 'en-US'
}

/** Every address the site does not name opens the landing, as the host serves it. */
export function pageOfPath(pathname: string): Page {
  return /^(\/pt)?\/waitlist$/.test(bare(pathname)) ? 'waitlist' : 'home'
}

export function pathOf(page: Page, locale: Locale): string {
  const tail = page === 'waitlist' ? '/waitlist' : ''
  return locale === 'pt-BR' ? `/pt${tail}` : tail || '/'
}

/** The address of the same page in `locale`, keeping the rest of the query. English is asked for outright. */
export function addressIn(locale: Locale, page: Page, search: string, hash = ''): string {
  const params = new URLSearchParams(search)
  if (locale === 'en-US') params.set(LOCALE_PARAM, locale)
  else params.delete(LOCALE_PARAM)
  const query = params.toString()
  return pathOf(page, locale) + (query ? `?${query}` : '') + hash
}

/**
 * Where a page that just opened should be instead, or null when it is in the right place. It
 * runs as an inline script before first paint (vite.config.ts writes it into each page), so it
 * uses nothing outside itself.
 */
export function addressFor(at: { pathname: string; search: string; hash: string }, languages: readonly string[]): string | null {
  const speaks = (tag: string | null | undefined) => {
    const lower = String(tag || '').trim().toLowerCase()
    return /^pt([-_]|$)/.test(lower) ? 'pt' : /^en([-_]|$)/.test(lower) ? 'en' : ''
  }
  const path = at.pathname.replace(/\.html$/, '').replace(/\/+$/, '')
  /* only the pages written in both languages */
  if (!/^(\/pt)?(\/waitlist)?$/.test(path)) return null
  const here = /^\/pt/.test(path) ? 'pt' : 'en'
  const params = new URLSearchParams(at.search)
  let want = speaks(params.get('lang'))
  if (!want) {
    want = here
    /* the first language the site speaks wins, so "fr, pt, en" is Portuguese and "de, en, pt" English */
    if (here === 'en') {
      for (const tag of languages) {
        const spoken = speaks(tag)
        if (spoken) {
          want = spoken
          break
        }
      }
    }
  }
  if (want === here) return null
  if (want === 'pt') params.delete('lang')
  const tail = /\/waitlist$/.test(path) ? '/waitlist' : ''
  const query = params.toString()
  return (want === 'pt' ? '/pt' + tail : tail || '/') + (query ? '?' + query : '') + at.hash
}
