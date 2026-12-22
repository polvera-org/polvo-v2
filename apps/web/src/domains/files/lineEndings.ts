const mark = '\uFEFF'

/** What a text field shows: every line ending as `\n`, and no byte order mark, which nobody can see or type. */
export const asShown = (text: string) => text.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n')

/**
 * Gives what was typed the byte order mark and the line endings of `saved`, the file on disk, so only the
 * edited lines change. New lines get the ending the file uses most.
 */
export function asSaved(typed: string, saved: string): string {
  const start = saved.startsWith(mark) ? mark : ''
  const counts = new Map<string, number>()
  for (const ending of saved.match(/\r\n?|\n/g) ?? []) counts.set(ending, (counts.get(ending) ?? 0) + 1)
  const usual = [...counts].sort((a, b) => b[1] - a[1])[0]?.[0] ?? '\n'
  if (counts.size < 2) return start + (usual === '\n' ? typed : typed.replaceAll('\n', usual))

  const lines = typed.split('\n')
  const endings = endingsOf(lines, saved.slice(start.length))
  let text = start
  let before = ''
  lines.forEach((line, i) => {
    let ending = i === lines.length - 1 ? '' : endings[i] || usual
    // `\r` and then `\n` would be read as one line ending.
    if (!line && before === '\r' && ending === '\n') ending = '\r'
    text += line + ending
    before = ending
  })
  return text
}

/** The most lines that one edit is compared over. Past this, the rest of the text counts as new. */
const reach = 1000

/** For each line, the ending of the line on disk that it was, if any. */
function endingsOf(lines: string[], saved: string): string[] {
  const parts = saved.split(/(\r\n?|\n)/)
  const old = parts.filter((_, i) => i % 2 === 0)
  const ending = (line: number) => parts[line * 2 + 1] ?? ''
  const endings: string[] = []

  let [end, oldEnd] = [lines.length, old.length]
  while (end && oldEnd && lines[end - 1] === old[oldEnd - 1]) endings[--end] = ending(--oldEnd)

  let [i, j] = [0, 0]
  while (i < end) {
    if (j < oldEnd && lines[i] === old[j]) {
      endings[i++] = ending(j++)
      continue
    }
    // The nearest place where both texts are the same again: `added` lines took the place of `removed` ones.
    let [added, removed] = [end - i, oldEnd - j]
    search: for (let distance = 1; distance <= Math.min(reach, end - i + oldEnd - j); distance++) {
      for (let a = Math.max(0, distance - (oldEnd - j)); a <= Math.min(distance, end - i); a++) {
        const r = distance - a
        const same = i + a < end && j + r < oldEnd && lines[i + a] === old[j + r]
        if (!same && !(i + a === end && j + r === oldEnd)) continue
        ;[added, removed] = [a, r]
        break search
      }
    }
    // The ending of a line stays with its last part when the line is split or joined.
    for (let k = 1; k <= Math.min(added, removed); k++) endings[i + added - k] = ending(j + removed - k)
    i += added
    j += removed
  }
  return endings
}
