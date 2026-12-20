/** The pairing code in a first-run link, `/#code=…`. */
export function codeFromHash(hash: string): string {
  return new URLSearchParams(hash.replace(/^#/, '')).get('code')?.trim() ?? ''
}

/** Reads the code of the first-run link once, and takes it out of the address and the history. */
export function takeLinkCode(): string {
  const code = codeFromHash(window.location.hash)
  if (code) window.history.replaceState(window.history.state, '', window.location.pathname + window.location.search)
  return code
}
