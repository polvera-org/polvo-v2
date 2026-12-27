/** An address on the web as the browser reads it, or null for anything else, such as `javascript:`, `data:` or a file. */
export function webAddress(text: string): string | null {
  // Longer than any address people share, and short enough to show.
  if (text.length > 10_000 || !URL.canParse(text)) return null
  const { protocol, href } = new URL(text)
  return protocol === 'https:' || protocol === 'http:' ? href : null
}
