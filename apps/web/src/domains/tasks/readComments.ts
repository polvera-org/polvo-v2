/** A line of the comments file. A line that is no comment shows as it is, so nothing gets lost. */
export type TaskComment = { by: string; at?: string; text: string } | { raw: string }

export function readComments(text: string): TaskComment[] {
  return text
    .replace(/^\uFEFF/, '')
    .split('\n')
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => {
      try {
        const { by, at, text } = JSON.parse(line)
        if (typeof by === 'string' && typeof text === 'string')
          return { by, text: text.trimEnd(), ...(typeof at === 'string' && Date.parse(at) && { at }) }
      } catch {
        // Not JSON, or half a line.
      }
      return { raw: line }
    })
}
