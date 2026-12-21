/* The legal pages: /terms and /privacy, each built as <name>.html from legal/<name>.md. */
export type LegalPageName = 'terms' | 'privacy'

const PATH = /^\/(terms|privacy)(\/|\.html)?$/

/** The legal page served at a path (also with a trailing slash or `.html`), if any. */
export function legalPageOf(pathname: string): LegalPageName | null {
  const name = PATH.exec(pathname)?.[1]
  return name === 'terms' || name === 'privacy' ? name : null
}
