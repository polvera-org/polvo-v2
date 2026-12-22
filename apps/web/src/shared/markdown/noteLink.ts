/** Splits the inside of `[[Note#Part|words]]`. Without words, the link shows its target. */
export function readNoteLink(inner: string): { name: string; href: string; words: string } {
  const [target, ...words] = inner.split('|')
  const [name, part] = target.split('#')
  return {
    name: name.trim(),
    href: encodeURIComponent(name.trim()) + (part?.trim() ? '#' + encodeURIComponent(part.trim()) : ''),
    words: words.join('|').trim() || target.trim(),
  }
}
