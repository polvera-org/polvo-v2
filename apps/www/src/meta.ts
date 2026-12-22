/*
 * What each page says about itself to search engines and link previews, in its own language.
 * The build writes one HTML file per page and language (build.mjs), each with its own title,
 * description, address and picture, and each pointing at the other language.
 */
import type { Content } from './content/en'
import { LOCALES, pathOf, type Locale, type Page } from './locale'

export const SITE = 'https://polvo.work'

const CARD: Record<Locale, string> = { 'en-US': '/og.png', 'pt-BR': '/og-pt.png' }
const OG_LOCALE: Record<Locale, string> = { 'en-US': 'en_US', 'pt-BR': 'pt_BR' }

const escape = (text: string) => text.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;')

export function headOf(page: Page, locale: Locale, t: Content): string {
  const title = escape(page === 'waitlist' ? t.meta.waitlistTitle : t.meta.title)
  const description = escape(page === 'waitlist' ? t.meta.waitlistDescription : t.meta.description)
  const url = SITE + pathOf(page, locale)
  return [
    `<title>${title}</title>`,
    `<meta name="description" content="${description}" />`,
    `<link rel="canonical" href="${url}" />`,
    ...LOCALES.map((other) => `<link rel="alternate" hreflang="${other}" href="${SITE + pathOf(page, other)}" />`),
    `<link rel="alternate" hreflang="x-default" href="${SITE + pathOf(page, 'en-US')}" />`,
    `<meta property="og:type" content="website" />`,
    `<meta property="og:site_name" content="Polvo" />`,
    `<meta property="og:locale" content="${OG_LOCALE[locale]}" />`,
    ...LOCALES.filter((other) => other !== locale).map((other) => `<meta property="og:locale:alternate" content="${OG_LOCALE[other]}" />`),
    `<meta property="og:url" content="${url}" />`,
    `<meta property="og:title" content="${title}" />`,
    `<meta property="og:description" content="${description}" />`,
    `<meta property="og:image" content="${SITE + CARD[locale]}" />`,
    `<meta property="og:image:width" content="1200" />`,
    `<meta property="og:image:height" content="630" />`,
    `<meta property="og:image:alt" content="${escape(`Polvo. ${t.meta.cardLine}`)}" />`,
    `<meta name="twitter:card" content="summary_large_image" />`,
  ].join('\n    ')
}
