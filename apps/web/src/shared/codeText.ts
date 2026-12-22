/** Text longer than this, in characters, is shown and edited as plain text. */
export const largeTextLimit = 200_000

/** What the highlighter calls the language of a file. A language it does not know stays plain. */
export function fileLanguage(name: string): string | undefined {
  const lower = name.toLowerCase()
  if (lower === 'dockerfile' || lower === 'makefile') return lower
  const extension = /[^.]\.([^.]+)$/.exec(lower)?.[1]
  return extension === 'plan' ? 'markdown' : extension
}
