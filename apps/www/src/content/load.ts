import type { Locale } from '../locale'
import type { Content } from './en'

/** The words of one language. Each is its own file to download, so a visitor gets only theirs. */
export function loadContent(locale: Locale): Promise<Content> {
  return locale === 'pt-BR' ? import('./pt').then((m) => m.pt) : import('./en').then((m) => m.en)
}
