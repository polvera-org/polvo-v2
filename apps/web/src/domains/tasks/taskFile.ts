/** Changes to the text of a task file. Each one touches only its own part, so the rest stays as someone else wrote it. */

const lineEnd = (text: string) => (text.includes('\r\n') ? '\r\n' : '\n')

/** Cuts a file at its frontmatter. The server reads it by the same rule: an empty line first makes `---` a rule. */
function cut(text: string) {
  const match = /^(\uFEFF?---\r?\n)(?![^\S\n]*\n)((?:[^\n]*\n)*?)(---(?:\r?\n|$))/.exec(text)
  if (!match) return { open: '', yaml: '', close: '', rest: text }
  const [all, open, yaml, close] = match
  return { open, yaml, close, rest: text.slice(all.length) }
}

/** Sets a line of the frontmatter, or removes it with `null`. */
export function setField(text: string, key: 'status' | 'order' | 'assignee', value: string | number | null): string {
  const { open, yaml, close, rest } = cut(text)
  const end = lineEnd(text)
  const line = value === null ? '' : `${key}: ${value}${end}`
  if (!open) return !line ? text : `---${end}${line}---${end}${text.replace(/^\uFEFF/, '')}`
  let found = false
  const lines = yaml.replace(new RegExp(`^${key}[ \\t]*:[^\\n]*\\n`, 'gm'), () => {
    if (found) return ''
    found = true
    return line
  })
  return open + lines + (found ? '' : line) + close + rest
}

export function setTitle(text: string, title: string): string {
  const { open, yaml, close, rest } = cut(text)
  const end = lineEnd(text)
  const old = /(?:^|\n)# [^\r\n]*/.exec(rest)
  const next = old
    ? rest.slice(0, old.index) + old[0].replace(/# .*/, () => `# ${title}`) + rest.slice(old.index + old[0].length)
    : `# ${title}${end}${rest && end}${rest}`
  return open + yaml + close + next
}

/** Cuts a file at its description: what follows the title, or all the text if it does not start with one. */
function cutBody(text: string) {
  const { rest } = cut(text)
  const title = /^(?:[^\S\n]*\n)*# [^\S\n]*\S[^\n]*(?:\n(?:\r?\n)?|$)/.exec(rest)?.[0] ?? ''
  return { head: text.slice(0, text.length - rest.length) + title, title, body: rest.slice(title.length) }
}

/** The description, without the line break at its end. */
export const bodyOf = (text: string) => cutBody(text).body.replace(/\r?\n$/, '')

export function setBody(text: string, body: string): string {
  if (body === bodyOf(text)) return text
  const { head, title, body: old } = cutBody(text)
  if (!body) return head
  const end = lineEnd(text)
  let start = head
  if (start && !start.endsWith('\n')) start += end
  if (title && (!old || /^\r?\n/.test(body)) && !/\n\r?\n$/.test(start)) start += end
  return start + body + end
}

export const newTask = (title: string, order: number) => `---\nstatus: todo\norder: ${order}\n---\n# ${title}\n`

/** A name for the folder of a new task that is not in `taken`. */
export function taskId(title: string, taken: Set<string>): string {
  const words = title
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .match(/[a-z0-9]+/g)
  let name = ''
  for (const word of words ?? ['task']) {
    if (name && name.length + word.length >= 48) break
    name += (name && '-') + word.slice(0, 48)
  }
  for (let n = 1; ; n++) {
    const id = n === 1 ? name : `${name}-${n}`
    if (!taken.has(id)) return id
  }
}
