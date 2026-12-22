const asShown = (text: string) => text.replace(/\r\n?/g, '\n')

/** The line ending the text uses most. */
function usualEnding(text: string) {
  const pairs = text.split('\r\n').length
  const [cr, lf] = [text.split('\r').length - pairs, text.split('\n').length - pairs]
  return pairs - 1 > Math.max(cr, lf) ? '\r\n' : cr > lf ? '\r' : '\n'
}

/**
 * A text field turns every line ending into `\n`. This gives what was typed the line endings of `text`, which
 * the field showed before, so only the edited part changes. New lines get the ending `saved`, the file on
 * disk, uses most.
 */
export function keepLineEndings(typed: string, text: string, saved: string): string {
  if (!text.includes('\r') && !saved.includes('\r')) return typed
  if (typed === asShown(saved)) return saved

  // The part before the edit and the part after it, a line ending at a time.
  let [start, from] = [0, 0]
  while (start < text.length && from < typed.length) {
    if (typed[from] !== (text[start] === '\r' ? '\n' : text[start])) break
    start += text.startsWith('\r\n', start) ? 2 : 1
    from++
  }
  let [end, to] = [text.length, typed.length]
  while (end > start && to > from) {
    if (typed[to - 1] !== (text[end - 1] === '\r' ? '\n' : text[end - 1])) break
    end -= text.endsWith('\r\n', end) ? 2 : 1
    to--
  }
  const edited = typed.slice(from, to).replaceAll('\n', usualEnding(saved || text))
  return text.slice(0, start) + edited + text.slice(end)
}
