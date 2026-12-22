/*
 * Each page as HTML, for the build (build.mjs): the visitor, a search engine and a link preview
 * all get the words before any script runs, and main.tsx then brings the same markup to life.
 */
import { renderToString } from 'react-dom/server'
import { en } from './content/en'
import { pt } from './content/pt'
import type { Locale, Page } from './locale'
import { headOf } from './meta'
import { Site } from './page/Site'

const CONTENT = { 'en-US': en, 'pt-BR': pt }

export function prerender(page: Page, locale: Locale): { head: string; body: string } {
  const content = CONTENT[locale]
  /* nothing is saved while prerendering */
  const save = () => Promise.reject(new Error('the prerender saves nothing'))
  return { head: headOf(page, locale, content), body: renderToString(<Site page={page} locale={locale} content={content} save={save} />) }
}
